// SPDX-License-Identifier: Apache-2.0
//! The session state types, shared by the Windows and Linux backends.

/// The lock flag of a session.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum LockState {
    /// The lock screen is showing (Windows `WTS_SESSIONSTATE_LOCK`; Linux: GNOME ScreenSaver
    /// active or logind `LockedHint`).
    Locked,
    /// Not locked (Windows `WTS_SESSIONSTATE_UNLOCK`; Linux: every source that answered says so).
    Unlocked,
    /// `WTS_SESSIONSTATE_UNKNOWN`, no Linux source answered, or the query failed. Counts as
    /// locked.
    Unknown,
}

/// Whether the session is attached to a display.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Connection {
    /// A user is attached: Windows `WTSActive` (console or remote); Linux logind session
    /// `Active` (the session is in the foreground of its seat).
    Active,
    /// Logged on but detached: Windows `WTSDisconnected` (RDP disconnect, fast user switching);
    /// Linux logind `Active=false` (another session holds the seat).
    Disconnected,
    /// Any other `WTS_CONNECTSTATE_CLASS`, with its value; `-1` when unknown (Linux: logind
    /// could not be asked).
    Other(i32),
}

/// What the OS says about the session this process runs in.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct SessionState {
    /// The session id. Windows: 0 is the services session, 1 is typically the first
    /// interactive user. Linux: the numeric logind session id (0 when it is not numeric or
    /// unknown).
    pub session_id: u32,
    /// Lock flag.
    pub lock: LockState,
    /// Connection state.
    pub connection: Connection,
}

impl SessionState {
    /// Fail closed: `true` unless the session is unlocked and active.
    pub fn is_locked(&self) -> bool {
        !self.is_interactive()
    }

    /// Unlocked and attached to a display: the only state in which Stream may run.
    pub fn is_interactive(&self) -> bool {
        self.lock == LockState::Unlocked && self.connection == Connection::Active
    }

    /// The state a failed query yields: unknown, so locked.
    pub fn unknown(session_id: u32) -> Self {
        Self {
            session_id,
            lock: LockState::Unknown,
            connection: Connection::Other(-1),
        }
    }
}
