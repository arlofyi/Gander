// SPDX-License-Identifier: Apache-2.0
//! Read-only firewall facts for the connectivity self-check (Linux).
//!
//! The live ruleset (nftables, iptables) and `ufw status` need root: measured on Ubuntu 26.04,
//! `ufw status` answers "You need to be root" and `nft list ruleset` "Operation not permitted",
//! and `/etc/ufw/user.rules` is `0640 root`. A standard user can read `/etc/ufw/ufw.conf`
//! (`ENABLED=`) and `/etc/default/ufw` (`DEFAULT_INPUT_POLICY=`), which say whether ufw is on and
//! what it does with inbound traffic no rule allows. That is all this module reports; it never
//! claims a rule exists or not, and it never changes firewall state.
//!
//! [`find_blocking_rules`] keeps the Windows signature: the rule list is always empty (no rule
//! can be read), and the second element carries a note only when ufw is enabled with a dropping
//! or rejecting inbound default, which may block Gander unless the owner allowed it.

use std::path::Path;

use gander_core::net::firewall::FirewallRule;

/// ufw's enable switch.
pub const UFW_CONF: &str = "/etc/ufw/ufw.conf";
/// ufw's default policies.
pub const UFW_DEFAULTS: &str = "/etc/default/ufw";

/// What can be read about the host firewall without root.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FirewallState {
    /// ufw is installed and disabled. Other nftables/iptables rules may still exist (unreadable).
    UfwDisabled,
    /// ufw is enabled; its default inbound policy (`ACCEPT`, `DROP`, `REJECT`), if readable.
    UfwEnabled {
        /// `DEFAULT_INPUT_POLICY`.
        default_input: Option<String>,
    },
    /// No ufw configuration: the firewall state is unknown without root.
    Unknown,
}

impl FirewallState {
    /// Whether inbound connections no rule allows are dropped or rejected.
    pub fn may_block_inbound(&self) -> bool {
        match self {
            Self::UfwEnabled { default_input } => default_input
                .as_deref()
                .is_none_or(|p| !p.eq_ignore_ascii_case("ACCEPT")),
            _ => false,
        }
    }
}

/// The value of `key` in a shell-style `KEY=value` file.
pub fn conf_value(text: &str, key: &str) -> Option<String> {
    text.lines()
        .map(str::trim)
        .filter(|l| !l.starts_with('#'))
        .filter_map(|l| l.split_once('='))
        .filter(|(k, _)| k.trim() == key)
        .map(|(_, v)| v.trim().trim_matches(|c| c == '"' || c == '\'').to_owned())
        .next_back()
}

/// The state from the two ufw files' text (`None` where a file is missing or unreadable).
pub fn state_from(ufw_conf: Option<&str>, ufw_defaults: Option<&str>) -> FirewallState {
    let Some(conf) = ufw_conf else {
        return FirewallState::Unknown;
    };
    let enabled = conf_value(conf, "ENABLED").is_some_and(|v| v.eq_ignore_ascii_case("yes"));
    if !enabled {
        return FirewallState::UfwDisabled;
    }
    FirewallState::UfwEnabled {
        default_input: ufw_defaults
            .and_then(|d| conf_value(d, "DEFAULT_INPUT_POLICY"))
            .filter(|p| !p.is_empty()),
    }
}

fn read(path: &str) -> Option<String> {
    std::fs::read_to_string(Path::new(path)).ok()
}

/// Reads what a standard user can see about the firewall.
pub fn firewall_state() -> FirewallState {
    state_from(read(UFW_CONF).as_deref(), read(UFW_DEFAULTS).as_deref())
}

/// The self-check note for a state, if it warrants one.
pub fn note_for(state: &FirewallState) -> Option<String> {
    if !state.may_block_inbound() {
        return None;
    }
    let policy = match state {
        FirewallState::UfwEnabled {
            default_input: Some(p),
        } => p.to_ascii_uppercase(),
        _ => "unknown".to_owned(),
    };
    Some(format!(
        "ufw is enabled with the default incoming policy {policy}; its rules need root to read, \
         so Gander cannot tell whether its port is allowed (check with `sudo ufw status verbose`, \
         allow with for example `sudo ufw allow in on tailscale0`)"
    ))
}

/// Same signature as on Windows. No rule can be read without root, so the list is always empty;
/// the notes say when ufw may block inbound connections. `exe` and `marker` are unused (ufw
/// rules are per port and interface, not per program).
pub fn find_blocking_rules(_exe: &str, _marker: &str) -> (Vec<FirewallRule>, Vec<String>) {
    (
        Vec::new(),
        note_for(&firewall_state()).into_iter().collect(),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    const CONF_ON: &str = "# /etc/ufw/ufw.conf\nENABLED=yes\nLOGLEVEL=low\n";
    const CONF_OFF: &str = "ENABLED=no\n";
    const DEFAULTS: &str =
        "IPV6=yes\n# comment\nDEFAULT_INPUT_POLICY=\"DROP\"\nDEFAULT_OUTPUT_POLICY=\"ACCEPT\"\n";

    #[test]
    fn ufw_files_parse() {
        assert_eq!(state_from(None, Some(DEFAULTS)), FirewallState::Unknown);
        assert_eq!(
            state_from(Some(CONF_OFF), Some(DEFAULTS)),
            FirewallState::UfwDisabled
        );
        let on = state_from(Some(CONF_ON), Some(DEFAULTS));
        assert_eq!(
            on,
            FirewallState::UfwEnabled {
                default_input: Some("DROP".into())
            }
        );
        assert!(on.may_block_inbound());
        assert!(note_for(&on).unwrap().contains("DROP"));
        let accept = state_from(Some(CONF_ON), Some("DEFAULT_INPUT_POLICY='ACCEPT'"));
        assert!(!accept.may_block_inbound());
        assert_eq!(note_for(&accept), None);
        let unreadable = state_from(Some(CONF_ON), None);
        assert!(unreadable.may_block_inbound(), "unknown policy: warn");
        assert_eq!(note_for(&FirewallState::UfwDisabled), None);
        assert_eq!(note_for(&FirewallState::Unknown), None);
        assert_eq!(conf_value("A=1\nA=2\n", "A").as_deref(), Some("2"));
    }

    #[test]
    fn reads_without_root_and_never_lists_rules() {
        let state = firewall_state();
        eprintln!("Linux firewall state on this machine: {state:?}");
        let (rules, notes) = find_blocking_rules("/usr/bin/gander-host", "gander");
        assert!(rules.is_empty());
        assert!(notes.len() <= 1);
    }
}
