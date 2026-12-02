// SPDX-License-Identifier: Apache-2.0
//! Window handles on Linux: the integer the engine and the lifecycle carry as `hwnd` is a key
//! into this table, which holds the portal session that captures the window and the process
//! Gander started for it (audio, close policy).
//!
//! Keys are never 0 and never reused within one host run, so a stale handle finds nothing
//! (the same "handles are re-checked" rule as on Windows).

use std::collections::HashMap;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, OnceLock};

use super::PortalSession;

/// One shared window.
#[derive(Debug, Clone)]
pub struct SharedWindow {
    /// The handle (registry key).
    pub id: u64,
    /// The portal session that captures it.
    pub session: PortalSession,
    /// The process Gander started for this launch (0: none, for example a picked window of an
    /// app that was already running).
    pub pid: u32,
    /// A title for logs and `stream.state` (the file name: Wayland does not tell other clients
    /// window titles).
    pub title: String,
}

fn table() -> &'static Mutex<HashMap<u64, Arc<SharedWindow>>> {
    static T: OnceLock<Mutex<HashMap<u64, Arc<SharedWindow>>>> = OnceLock::new();
    T.get_or_init(|| Mutex::new(HashMap::new()))
}

/// First handle value: far from small integers a test or a caller might pass by mistake.
const BASE: u64 = 0x4744_0000;
static NEXT: AtomicU64 = AtomicU64::new(BASE);

/// Registers a window and returns it with its new handle.
pub fn register(session: PortalSession, pid: u32, title: String) -> Arc<SharedWindow> {
    let id = NEXT.fetch_add(1, Ordering::Relaxed) + 1;
    let w = Arc::new(SharedWindow {
        id,
        session,
        pid,
        title,
    });
    table()
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .insert(id, Arc::clone(&w));
    w
}

/// The window behind `id`, if it is still registered and its session open.
pub fn get(id: u64) -> Option<Arc<SharedWindow>> {
    let t = table().lock().unwrap_or_else(|e| e.into_inner());
    t.get(&id).filter(|w| !w.session.is_closed()).cloned()
}

/// Removes `id` and closes its session.
pub fn remove(id: u64) -> Option<Arc<SharedWindow>> {
    let w = table()
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .remove(&id);
    if let Some(w) = &w {
        w.session.close();
    }
    w
}

/// The most recently registered window whose session is open (the clipboard bridge's target).
pub fn latest() -> Option<Arc<SharedWindow>> {
    let t = table().lock().unwrap_or_else(|e| e.into_inner());
    t.values()
        .filter(|w| !w.session.is_closed())
        .max_by_key(|w| w.id)
        .cloned()
}

/// Closes every session (the kill switch).
pub fn close_all() {
    let all: Vec<_> = table()
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .drain()
        .map(|(_, w)| w)
        .collect();
    for w in all {
        w.session.close();
    }
}
