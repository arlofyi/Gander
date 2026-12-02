// SPDX-License-Identifier: Apache-2.0
//! One-shot D-Bus calls off the caller's thread.
//!
//! zbus is async (tokio flavour). The public functions of this module tree are synchronous, like
//! their Windows counterparts, and some callers run inside a tokio runtime (the host state probe
//! polls from a task), where blocking on another runtime would panic. So every call runs on a
//! short-lived thread with its own current-thread runtime, a fresh connection and a timeout. A
//! connection costs a few milliseconds; the callers ask at most every few seconds.

use std::future::Future;
use std::io;
use std::sync::mpsc;
use std::time::Duration;

use zbus::Connection;
use zbus::zvariant::OwnedValue;

/// Longest a one-shot query may take (connection setup included).
pub(crate) const CALL_TIMEOUT: Duration = Duration::from_secs(3);

/// Which bus.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Bus {
    /// The user's session bus (GNOME Shell, Mutter).
    Session,
    /// The system bus (logind, UPower).
    System,
}

/// Opens a connection to `bus`.
pub(crate) async fn connect(bus: Bus) -> zbus::Result<Connection> {
    match bus {
        Bus::Session => Connection::session().await,
        Bus::System => Connection::system().await,
    }
}

/// A current-thread runtime for D-Bus work on a thread of our own.
pub(crate) fn runtime() -> io::Result<tokio::runtime::Runtime> {
    tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
}

/// Runs `f` on a new thread with its own runtime and waits at most [`CALL_TIMEOUT`].
pub(crate) fn run<T, F, Fut>(what: &'static str, f: F) -> io::Result<T>
where
    T: Send + 'static,
    F: FnOnce() -> Fut + Send + 'static,
    Fut: Future<Output = zbus::Result<T>>,
{
    let (tx, rx) = mpsc::sync_channel(1);
    std::thread::Builder::new()
        .name(format!("gander-dbus-{what}"))
        .spawn(move || {
            let result = runtime().and_then(|rt| {
                rt.block_on(async {
                    match tokio::time::timeout(CALL_TIMEOUT, f()).await {
                        Ok(r) => r.map_err(|e| io::Error::other(format!("{what}: {e}"))),
                        Err(_) => Err(io::Error::new(
                            io::ErrorKind::TimedOut,
                            format!("{what}: timed out"),
                        )),
                    }
                })
            });
            let _ = tx.send(result);
        })?;
    rx.recv_timeout(CALL_TIMEOUT + Duration::from_secs(1))
        .map_err(|_| io::Error::new(io::ErrorKind::TimedOut, format!("{what}: timed out")))?
}

/// `org.freedesktop.DBus.Properties.Get`.
pub(crate) async fn get_property(
    conn: &Connection,
    destination: &str,
    path: &str,
    interface: &str,
    property: &str,
) -> zbus::Result<OwnedValue> {
    let reply = conn
        .call_method(
            Some(destination),
            path,
            Some("org.freedesktop.DBus.Properties"),
            "Get",
            &(interface, property),
        )
        .await?;
    let body = reply.body();
    let value: zbus::zvariant::Value<'_> = body.deserialize()?;
    // `Get` returns a variant; unwrap one level if the value is still wrapped.
    let value = match value {
        zbus::zvariant::Value::Value(inner) => *inner,
        other => other,
    };
    Ok(value.try_into_owned()?)
}

/// A boolean property.
pub(crate) async fn get_bool(
    conn: &Connection,
    destination: &str,
    path: &str,
    interface: &str,
    property: &str,
) -> zbus::Result<bool> {
    let v = get_property(conn, destination, path, interface, property).await?;
    Ok(bool::try_from(v)?)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The host state probe calls the synchronous functions from a tokio task: that must not
    /// panic ("cannot start a runtime from within a runtime") nor need a bus.
    #[test]
    fn runs_inside_a_tokio_runtime() {
        let rt = tokio::runtime::Builder::new_multi_thread()
            .worker_threads(1)
            .enable_all()
            .build()
            .unwrap();
        let v = rt.block_on(async { run("test", || async { Ok(7u8) }) });
        assert_eq!(v.unwrap(), 7);
        let slow = run("slow", || async {
            tokio::time::sleep(CALL_TIMEOUT * 2).await;
            Ok(())
        });
        assert_eq!(slow.unwrap_err().kind(), io::ErrorKind::TimedOut);
    }
}
