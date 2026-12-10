# Linux session and network findings (2026-12-02)

What the Linux implementations of `gander_win::net`, `gander_win::session` and
`gander_win::sysinfo` (ADR-0009 #4, #5) were measured against. Machine: Ubuntu 26.04.1 LTS,
kernel 7.0.0, GNOME Shell 50.1 on Wayland, systemd 259, UPower 1.91, tailscaled 1.104.7 (TUN
mode). The tests ran from a process outside any logind session (no `$XDG_SESSION_ID`), the same
situation as a host started by a systemd user unit; the screen was locked during the whole run
(nobody at the computer).

## Session lock

| Source | Call | Measured |
| --- | --- | --- |
| GNOME Shell | `org.gnome.ScreenSaver.GetActive` (session bus) | `true` while locked |
| logind | `Session.LockedHint` of `/org/freedesktop/login1/session/auto` | `true` while locked |
| logind | `Session.Active`, `State`, `Type`, `Class` | `true`, `active`, `wayland`, `user` |
| logind | `/org/freedesktop/login1/session/self` | does not exist for a process outside a session |

- `query_session_state()` answered `SessionState { session_id: 2, lock: Locked, connection:
  Active }` in about 8 ms (two fresh bus connections, five calls).
- The caller's session is found from `$XDG_SESSION_ID`, then `GetSessionByPID`, then the `Id` of
  `session/auto` (the user's display session) resolved to its canonical path with `GetSession`,
  because `PropertiesChanged` is emitted on the canonical path (`.../session/_32`), not the alias.
- Rule (fail closed): locked if either source says locked; unlocked only if at least one answered
  and none said locked; `Active=false` (another session holds the seat) or no logind answer
  counts as locked.
- `watch()` subscribes to `org.gnome.ScreenSaver.ActiveChanged` and logind `PropertiesChanged`
  on the session object, then queries, then re-queries every 15 s. Subscribing worked on both
  buses. A lock signal overrides the query at once; an unlock signal only triggers a re-query
  (stricter than Windows, where the unlock notification wins, because two sources can disagree
  for a moment). The live lock to unlock transition was NOT observed (the screen stayed locked);
  that needs someone at the computer: `cargo test -p gander-win live_query_and_watcher --
  --ignored --nocapture`, then lock and unlock with a watcher running.

## Idle, power, keep-awake

- `org.gnome.Mutter.IdleMonitor.GetIdletime` on `/org/gnome/Mutter/IdleMonitor/Core`: works from
  outside the session (about 1276 s idle at the time of the run).
- UPower: `OnBattery=false`; DisplayDevice `IsPresent=true`, `Type=2` (battery),
  `Percentage=100`, `State=4` (fully charged) -> `PowerStatus { ac_online: Some(true),
  has_battery: true, battery_percent: Some(100) }`.
- `KeepAwake`: logind `Inhibit("idle:sleep", "Gander", ..., "block")` was granted to the
  unprivileged process outside a session (it shows in `systemd-inhibit --list`); GNOME
  `org.gnome.SessionManager.Inhibit(..., flags 4|8)` was granted too, and
  `IsInhibited(8)`/`IsInhibited(4)` turned `true`. GNOME's idle blanking and auto-lock follow the
  session manager's inhibitors, so both are taken. After drop: no inhibitor listed,
  `IsInhibited(8)` `false`.
- D-Bus calls run on a short-lived thread with a current-thread tokio runtime and a 3 s timeout,
  so the synchronous API can be called from inside the host's tokio runtime (tested).

## Network

- `getifaddrs`: `lo`, two physical interfaces, `tailscale0`, a libvirt bridge. `tailscale0` is a
  TUN device (`/sys/class/net/tailscale0/tun_flags` exists, `type` 65534), flags
  `UP,LOWER_UP,RUNNING`, three addresses (100.x.y.z, an `fd7a:115c:a1e0::` address and an IPv6
  link-local). It is reported with the description `Tailscale Tunnel`, so the core planner treats
  it exactly like the Windows Wintun adapter and serves only its tailnet-range addresses.
- Netlink: a `NETLINK_ROUTE` socket bound to `RTMGRP_LINK|RTMGRP_IPV4_IFADDR|RTMGRP_IPV6_IFADDR`
  needs no privilege. Link messages are only acted on when `IFF_UP`/`IFF_RUNNING` change (Wi-Fi
  drivers send `RTM_NEWLINK` for wireless events). A live address change was not triggered
  (that needs root or a network change); the parser and filter are unit-tested.
- Tailscale LocalAPI: `/run/tailscale/tailscaled.sock`, `srw-rw-rw- root`. `GET
  /localapi/v0/status` with `Host: local-tailscaled.sock` answers `200`, `Transfer-Encoding:
  chunked`, `Connection: close`, as an unprivileged user. `whois` of this node's own 100.x.y.z
  address returns the node; `whois` of 127.0.0.1 is `404` (no identity). `/localapi/v0/prefs` is
  readable unprivileged (Shields Up off). The CLI (`/usr/bin/tailscale whois --json`, `status
  --json`) gives the same answers.
- Listening sockets: `/proc/self/net/tcp{,6}` (hex addresses in host byte order, `st` `0A` =
  LISTEN) matched with the `socket:[inode]` links of `/proc/self/fd`.
- Exclusive binding: Linux has no `SO_EXCLUSIVEADDRUSE`. With `SO_REUSEADDR` and `SO_REUSEPORT`
  off on our listener (the defaults; `set_exclusive_address_use` turns them off explicitly), a
  second socket with both options set gets `EADDRINUSE` for the same address and for
  `0.0.0.0` on that port (tested).
- Firewall: `ufw status` ("You need to be root"), `nft list ruleset` ("Operation not
  permitted") and `/etc/ufw/user.rules` (`0640 root`) are not readable. `/etc/ufw/ufw.conf`
  (`ENABLED=no` here) and `/etc/default/ufw` (`DEFAULT_INPUT_POLICY="DROP"`) are. The self-check
  therefore reports only "ufw is enabled with a dropping default" when that is the case, and
  never claims a rule.

## OS version

`/etc/os-release` `PRETTY_NAME` plus `uname` release: `Ubuntu 26.04.1 LTS (Linux 7.0.0-44-generic)`.
