// SPDX-License-Identifier: Apache-2.0
//! The clipboard for the Stream clipboard bridge on Linux (ADR-0009 #9): the portal `Clipboard`
//! interface on the Stream session's own portal session, behind
//! [`gander_core::clipboard::ClipboardBackend`].
//!
//! - **Text only**: `text/plain;charset=utf-8`. Reading another type reads as "no text".
//! - **Which session**: the most recently shared window's session
//!   ([`crate::portal::registry::latest`]); a Wayland client cannot reach the clipboard without
//!   focus, and the portal grants it only to a started RemoteDesktop session. Without one, every
//!   call fails ([`BackendError::Failed`]).
//! - **Writing** offers the text (`SetSelection`); it is handed over when an application pastes
//!   (the portal module answers `SelectionTransfer`).
//! - **Size**: more than [`MAX_TEXT_BYTES`] is [`BackendError::TooLarge`]; nothing is read past it.
//! - Nothing here logs clipboard content.

use std::time::Duration;

use gander_core::clipboard::{BackendError, ClipboardBackend, MAX_TEXT_BYTES, to_lf};

use crate::portal::{PortalError, registry};

/// The system clipboard (module documentation).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SystemClipboard {
    /// Kept for API parity with Windows; one attempt is made.
    pub attempts: u32,
    /// Kept for API parity with Windows.
    pub delay: Duration,
}

impl Default for SystemClipboard {
    fn default() -> Self {
        Self {
            attempts: 1,
            delay: Duration::from_millis(25),
        }
    }
}

/// The clipboard as it was (tests and diagnostics).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Snapshot {
    /// No text on it.
    Empty,
    /// Text, as UTF-16 units (the Windows shape).
    Text(Vec<u16>),
    /// Not restorable.
    Unrestorable,
}

fn backend(e: PortalError) -> BackendError {
    match e {
        PortalError::Failed(m) if m == "too large" => BackendError::TooLarge,
        _ => BackendError::Failed(0),
    }
}

impl SystemClipboard {
    fn session() -> Result<crate::portal::PortalSession, BackendError> {
        registry::latest()
            .map(|w| w.session.clone())
            .filter(|s| s.clipboard_enabled())
            .ok_or(BackendError::Failed(0))
    }

    /// Reads the text as it is (no line-end conversion).
    fn read_raw(&self) -> Result<Option<String>, BackendError> {
        let s = Self::session()?;
        // A little more than the limit, so CRLF text that fits after conversion is not refused.
        let bytes = s.selection_read(MAX_TEXT_BYTES + 4096).map_err(backend)?;
        let Some(bytes) = bytes else { return Ok(None) };
        String::from_utf8(bytes)
            .map(Some)
            .map_err(|_| BackendError::Failed(0))
    }

    /// The available formats: `[1]` when text is there, empty otherwise (diagnostics).
    pub fn formats(&self) -> Result<Vec<u32>, BackendError> {
        Ok(match self.read_raw()? {
            Some(_) => vec![1],
            None => Vec::new(),
        })
    }

    /// The clipboard as it is.
    pub fn snapshot(&self) -> Result<Snapshot, BackendError> {
        Ok(match self.read_raw()? {
            Some(t) => Snapshot::Text(t.encode_utf16().collect()),
            None => Snapshot::Empty,
        })
    }

    /// Puts a snapshot back (text only).
    pub fn restore(&self, snapshot: &Snapshot) -> Result<(), BackendError> {
        match snapshot {
            Snapshot::Text(units) => {
                let s = Self::session()?;
                s.set_selection(&String::from_utf16_lossy(units))
                    .map_err(backend)
            }
            Snapshot::Empty | Snapshot::Unrestorable => Ok(()),
        }
    }
}

impl ClipboardBackend for SystemClipboard {
    fn get_text(&self) -> Result<Option<String>, BackendError> {
        let Some(t) = self.read_raw()? else {
            return Ok(None);
        };
        let t = to_lf(&t).into_owned();
        if t.len() > MAX_TEXT_BYTES {
            return Err(BackendError::TooLarge);
        }
        Ok(Some(t))
    }

    fn set_text(&self, text: &str) -> Result<(), BackendError> {
        if text.len() > MAX_TEXT_BYTES {
            return Err(BackendError::TooLarge);
        }
        Self::session()?.set_selection(text).map_err(backend)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn without_a_session_the_clipboard_is_unavailable() {
        let c = SystemClipboard::default();
        assert_eq!(c.get_text(), Err(BackendError::Failed(0)));
        assert_eq!(c.set_text("x"), Err(BackendError::Failed(0)));
        let big = "a".repeat(MAX_TEXT_BYTES + 1);
        assert_eq!(c.set_text(&big), Err(BackendError::TooLarge));
    }
}
