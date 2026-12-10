// SPDX-License-Identifier: Apache-2.0
//! The tray icon and notifications on Linux (ADR-0009 #13).
//!
//! - **Tray**: an AppIndicator (libayatana-appindicator through the `libappindicator` crate, GTK 3;
//!   it registers a StatusNotifierItem). `tray-icon` is not used on Linux: its AppIndicator backend
//!   pulls `dirs`, whose `option-ext` dependency is MPL-2.0, outside the licence policy. GTK must
//!   run its own main loop, and winit (eframe) owns the main thread, so the indicator lives on a
//!   `gander-tray` thread that runs `gtk::main`. [`Tray`] is a handle: updates are sent to that
//!   thread through `glib::MainContext::invoke`. AppIndicator delivers no clicks, only the menu,
//!   so there is no flyout on Linux (the menu has the same four commands) and no tooltip. The four
//!   state icons are written once as PNGs to `$XDG_RUNTIME_DIR/gander/tray` (0700), the icon
//!   theme path of the indicator. The icon needs a StatusNotifier host: on GNOME that is the
//!   AppIndicator extension, which Ubuntu ships but which may be turned off (it was on the machine
//!   this was measured on); without one the host says so on start and stays reachable from the
//!   app menu (`gander --open`).
//! - **Notifications**: `org.freedesktop.Notifications.Notify` on the session bus (zbus), from a
//!   `gander-notify` thread with its own small runtime, so the call works whether or not the
//!   caller is inside the host's tokio runtime. The "is viewing" notice is sent with critical
//!   urgency, which GNOME keeps on screen until it is dismissed.

use std::cell::RefCell;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{SyncSender, sync_channel};
use std::time::Duration;

use gtk::glib;
use gtk::prelude::*;
use libappindicator::{AppIndicator, AppIndicatorStatus};

use super::{Command, Sender, TrayState, pause_label};
use crate::ui::autostart::linux::APP_ID;

/// How long `Tray::new` waits for the GTK thread to report, and `notify` for the bus to answer.
const REPLY_TIMEOUT: Duration = Duration::from_secs(5);

/// The icon edge written for the indicator (panels scale it to their size).
const ICON_SIZE: u32 = 32;

/// The indicator and the pause item, owned by the GTK thread.
struct Indicator {
    indicator: AppIndicator,
    pause: gtk::MenuItem,
    /// "Update available: Gander X.Y.Z" and its separator, hidden until an update is announced.
    update: gtk::MenuItem,
    update_sep: gtk::SeparatorMenuItem,
}

thread_local! {
    static TRAY: RefCell<Option<Indicator>> = const { RefCell::new(None) };
}

/// The icon name (file stem in the icon folder) of a state.
fn icon_name(state: TrayState) -> String {
    format!("gander-tray-{}", state.name())
}

/// Writes the four state icons to `dir` (created 0700).
fn write_icons(dir: &Path) -> Result<(), String> {
    use std::os::unix::fs::DirBuilderExt as _;
    std::fs::DirBuilder::new()
        .recursive(true)
        .mode(0o700)
        .create(dir)
        .map_err(|e| format!("{}: {e}", dir.display()))?;
    for state in TrayState::ALL {
        let path = dir.join(format!("{}.png", icon_name(state)));
        let bytes = crate::ui::icons::tray_png_bytes(state, ICON_SIZE);
        if std::fs::read(&path).ok().as_deref() != Some(bytes) {
            std::fs::write(&path, bytes).map_err(|e| format!("{}: {e}", path.display()))?;
        }
    }
    Ok(())
}

fn icon_dir() -> Result<PathBuf, String> {
    crate::single_instance::runtime_dir()
        .map(|d| d.join("tray"))
        .ok_or_else(|| "XDG_RUNTIME_DIR is not set".to_owned())
}

/// Builds the menu and the indicator on the GTK thread. Menu picks go straight to `commands`.
fn build(
    commands: &Sender<Command>,
    wake: &std::sync::Arc<dyn Fn() + Send + Sync>,
) -> Result<Indicator, String> {
    let dir = icon_dir()?;
    write_icons(&dir)?;
    let menu = gtk::Menu::new();
    let item = |label: &str, cmd: Command| {
        let item = gtk::MenuItem::with_label(label);
        let tx = commands.clone();
        let wake = std::sync::Arc::clone(wake);
        item.connect_activate(move |_| {
            let _ = tx.send(cmd);
            wake();
        });
        item
    };
    let open = item("Open Gander", Command::Open);
    let pause = item(&pause_label(false), Command::TogglePause);
    let kill = item("Disconnect everyone", Command::KillSwitch);
    let quit = item("Quit Gander", Command::Quit);
    let update = item(&super::update_label(""), Command::Update);
    let update_sep = gtk::SeparatorMenuItem::new();
    menu.append(&update);
    menu.append(&update_sep);
    menu.append(&open);
    menu.append(&gtk::SeparatorMenuItem::new());
    menu.append(&pause);
    menu.append(&kill);
    menu.append(&gtk::SeparatorMenuItem::new());
    menu.append(&quit);
    menu.show_all();
    update.hide();
    update_sep.hide();
    let dir = dir.to_str().ok_or("the runtime folder is not UTF-8")?;
    let mut indicator = AppIndicator::with_path(APP_ID, &icon_name(TrayState::Idle), dir);
    indicator.set_title("Gander");
    indicator.set_icon_full(&icon_name(TrayState::Idle), "Gander");
    indicator.set_menu(&mut menu.clone());
    indicator.set_status(AppIndicatorStatus::Active);
    Ok(Indicator {
        indicator,
        pause,
        update,
        update_sep,
    })
}

/// A handle to the indicator on the GTK thread. Dropping it removes the icon and ends the thread.
pub struct Tray {
    shown: Option<(TrayState, String, bool)>,
    update_shown: Option<String>,
    notifier: Notifier,
}

impl std::fmt::Debug for Tray {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Tray")
            .field("shown", &self.shown)
            .finish_non_exhaustive()
    }
}

impl Tray {
    /// Starts the GTK thread and creates the indicator with its menu there. `commands` receives
    /// what the owner picks; `wake` is called after each send.
    pub fn new(
        commands: Sender<Command>,
        wake: impl Fn() + Send + Sync + 'static,
    ) -> Result<Self, String> {
        let wake: std::sync::Arc<dyn Fn() + Send + Sync> = std::sync::Arc::new(wake);
        let (ready_tx, ready_rx) = sync_channel::<Result<(), String>>(1);
        std::thread::Builder::new()
            .name("gander-tray".to_owned())
            .spawn(move || gtk_thread(&ready_tx, &commands, &wake))
            .map_err(|e| format!("cannot start the tray thread: {e}"))?;
        ready_rx
            .recv_timeout(REPLY_TIMEOUT)
            .map_err(|_| "the tray thread did not start".to_owned())??;
        if !tray_host_present() {
            // The indicator is registered and appears as soon as a tray host starts (libayatana
            // re-registers); until then the app menu entry and the notifications still work.
            eprintln!(
                "no system tray host on this desktop (org.kde.StatusNotifierWatcher): the Gander \
                 icon stays hidden until one runs. On GNOME enable the AppIndicator extension \
                 (gnome-extensions enable ubuntu-appindicators@ubuntu.com); Gander also opens \
                 from the app menu"
            );
        }
        Ok(Self {
            shown: None,
            update_shown: None,
            notifier: Notifier::start(),
        })
    }

    /// Shows `state`; `paused` sets the pause item's text. The tooltip is kept for parity (the
    /// AppIndicator protocol has none). Only changes what differs from the last call.
    pub fn show(&mut self, state: TrayState, tooltip: &str, paused: bool) -> Result<(), String> {
        let key = (state, tooltip.to_owned(), paused);
        if self.shown.as_ref() == Some(&key) {
            return Ok(());
        }
        let new_icon = (self.shown.as_ref().map(|s| s.0) != Some(state)).then(|| icon_name(state));
        let new_label =
            (self.shown.as_ref().map(|s| s.2) != Some(paused)).then(|| pause_label(paused));
        glib::MainContext::default().invoke(move || {
            TRAY.with_borrow_mut(|tray| {
                if let Some(t) = tray.as_mut() {
                    if let Some(name) = &new_icon {
                        t.indicator.set_icon_full(name, "Gander");
                    }
                    if let Some(label) = &new_label {
                        t.pause.set_label(label);
                    }
                }
            });
        });
        self.shown = Some(key);
        Ok(())
    }

    /// Shows "Update available: Gander X.Y.Z" at the top of the menu, or hides it.
    pub fn show_update(&mut self, version: Option<&str>) -> Result<(), String> {
        if self.update_shown.as_deref() == version {
            return Ok(());
        }
        let label = version.map(super::update_label);
        glib::MainContext::default().invoke(move || {
            TRAY.with_borrow_mut(|tray| {
                if let Some(t) = tray.as_mut() {
                    match &label {
                        Some(l) => {
                            t.update.set_label(l);
                            t.update.show();
                            t.update_sep.show();
                        }
                        None => {
                            t.update.hide();
                            t.update_sep.hide();
                        }
                    }
                }
            });
        });
        self.update_shown = version.map(str::to_owned);
        Ok(())
    }

    /// Shows a plain desktop notification. Errors when no notification server answers; the
    /// caller then falls back to its own window.
    pub fn notify(&self, title: &str, body: &str) -> Result<(), String> {
        self.notifier.notify(title, body, Urgency::Normal)
    }

    /// Shows a notification that stays until it is dismissed (someone is viewing this computer).
    pub fn notify_urgent(&self, title: &str, body: &str) -> Result<(), String> {
        self.notifier.notify(title, body, Urgency::Critical)
    }
}

impl Drop for Tray {
    fn drop(&mut self) {
        glib::MainContext::default().invoke(|| {
            TRAY.with_borrow_mut(|tray| {
                if let Some(mut t) = tray.take() {
                    t.indicator.set_status(AppIndicatorStatus::Passive);
                }
            });
            gtk::main_quit();
        });
    }
}

fn gtk_thread(
    ready: &SyncSender<Result<(), String>>,
    commands: &Sender<Command>,
    wake: &std::sync::Arc<dyn Fn() + Send + Sync>,
) {
    if let Err(e) = gtk::init() {
        let _ = ready.send(Err(format!("GTK could not start: {e}")));
        return;
    }
    match build(commands, wake) {
        Ok(tray) => {
            TRAY.with_borrow_mut(|t| *t = Some(tray));
            let _ = ready.send(Ok(()));
            gtk::main();
        }
        Err(e) => {
            let _ = ready.send(Err(e));
        }
    }
}

/// Whether a StatusNotifier host (the GNOME AppIndicator extension, KDE Plasma, waybar...) owns
/// `org.kde.StatusNotifierWatcher` on the session bus. `true` when the bus cannot be asked.
pub fn tray_host_present() -> bool {
    // On its own thread: the caller may be inside the host's tokio runtime, where a nested
    // `block_on` panics ("Cannot start a runtime from within a runtime").
    std::thread::Builder::new()
        .name("gander-tray-probe".into())
        .spawn(tray_host_present_blocking)
        .ok()
        .and_then(|h| h.join().ok())
        .unwrap_or(true)
}

fn tray_host_present_blocking() -> bool {
    let Ok(rt) = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
    else {
        return true;
    };
    rt.block_on(async {
        let Ok(conn) = zbus::Connection::session().await else {
            return true;
        };
        let reply = conn
            .call_method(
                Some("org.freedesktop.DBus"),
                "/org/freedesktop/DBus",
                Some("org.freedesktop.DBus"),
                "NameHasOwner",
                &("org.kde.StatusNotifierWatcher",),
            )
            .await;
        match reply {
            Ok(msg) => msg.body().deserialize::<bool>().unwrap_or(true),
            Err(_) => true,
        }
    })
}

/// Freedesktop notification urgency.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Urgency {
    /// Shown for a while, then kept in the message list.
    Normal,
    /// Stays on screen until dismissed.
    Critical,
}

impl Urgency {
    fn byte(self) -> u8 {
        match self {
            Self::Normal => 1,
            Self::Critical => 2,
        }
    }
}

/// The body markup subset notification servers accept: `&`, `<` and `>` are escaped so a device
/// or file name is always shown as text.
pub fn escape_body(text: &str) -> String {
    text.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
}

type Request = (String, String, Urgency, SyncSender<Result<(), String>>);

/// Sends notifications from its own thread (see the module docs).
#[derive(Debug, Clone)]
pub struct Notifier {
    tx: Option<SyncSender<Request>>,
}

impl Notifier {
    /// Starts the notification thread. It connects to the session bus on first use.
    pub fn start() -> Self {
        let (tx, rx) = sync_channel::<Request>(16);
        let started = std::thread::Builder::new()
            .name("gander-notify".to_owned())
            .spawn(move || {
                let Ok(rt) = tokio::runtime::Builder::new_current_thread()
                    .enable_all()
                    .build()
                else {
                    return;
                };
                let mut conn: Option<zbus::Connection> = None;
                while let Ok((title, body, urgency, reply)) = rx.recv() {
                    let result = rt.block_on(async {
                        if conn.is_none() {
                            conn = Some(
                                zbus::Connection::session()
                                    .await
                                    .map_err(|e| format!("no session bus: {e}"))?,
                            );
                        }
                        let c = conn.as_ref().ok_or("no session bus")?;
                        send(c, &title, &body, urgency).await
                    });
                    if result.is_err() {
                        conn = None;
                    }
                    let _ = reply.send(result);
                }
            })
            .is_ok();
        Self {
            tx: started.then_some(tx),
        }
    }

    /// Shows one notification and waits (briefly) for the server to accept it.
    pub fn notify(&self, title: &str, body: &str, urgency: Urgency) -> Result<(), String> {
        let tx = self.tx.as_ref().ok_or("no notification thread")?;
        let (reply_tx, reply_rx) = sync_channel(1);
        tx.try_send((title.to_owned(), body.to_owned(), urgency, reply_tx))
            .map_err(|_| "the notification queue is full".to_owned())?;
        reply_rx
            .recv_timeout(REPLY_TIMEOUT)
            .map_err(|_| "the notification server did not answer".to_owned())?
    }
}

async fn send(
    conn: &zbus::Connection,
    title: &str,
    body: &str,
    urgency: Urgency,
) -> Result<(), String> {
    use zbus::zvariant::Value;
    let mut hints: HashMap<&str, Value<'_>> = HashMap::new();
    hints.insert("urgency", Value::U8(urgency.byte()));
    hints.insert("desktop-entry", Value::from(APP_ID));
    let actions: Vec<&str> = Vec::new();
    let body = escape_body(body);
    // Expire after the server's default for a normal notice; a critical one never expires.
    let timeout: i32 = -1;
    conn.call_method(
        Some("org.freedesktop.Notifications"),
        "/org/freedesktop/Notifications",
        Some("org.freedesktop.Notifications"),
        "Notify",
        &(
            "Gander",
            0u32,
            APP_ID,
            title,
            body.as_str(),
            actions,
            hints,
            timeout,
        ),
    )
    .await
    .map(drop)
    .map_err(|e| format!("the notification was refused: {e}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_in_a_notification_are_text_not_markup() {
        assert_eq!(
            escape_body("<b>Pixel</b> & co"),
            "&lt;b&gt;Pixel&lt;/b&gt; &amp; co"
        );
    }

    /// The host calls this from inside its tokio runtime; a nested `block_on` used to panic.
    #[test]
    fn tray_probe_is_safe_inside_a_runtime() {
        let rt = tokio::runtime::Builder::new_multi_thread().build().unwrap();
        rt.block_on(async {
            let _ = tray_host_present();
        });
    }

    #[test]
    fn viewing_is_critical() {
        assert_eq!(Urgency::Critical.byte(), 2);
        assert_eq!(Urgency::Normal.byte(), 1);
    }

    /// Shows a real notification on this desktop. Run by hand in a desktop session:
    /// `cargo test -p gander-host --lib notify_live -- --ignored`.
    #[test]
    #[ignore = "shows a notification on the desktop"]
    fn notify_live() {
        Notifier::start()
            .notify("Gander test", "A plain test notification.", Urgency::Normal)
            .unwrap();
    }
}
