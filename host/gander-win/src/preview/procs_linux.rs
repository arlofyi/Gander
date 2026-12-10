// SPDX-License-Identifier: Apache-2.0
//! Linux process helpers (`preview::procs` on Linux), read from `/proc`: the same functions as the
//! Windows module, plus what the LibreOffice converter needs to make sure nothing it started
//! outlives the conversion.
//!
//! Times are clock ticks since boot (the unit of `starttime` in `/proc/<pid>/stat`), so
//! [`now_filetime`] and [`started_at`] compare with each other as the Windows FILETIME values do.
//! Microsoft Office does not run on Linux: the Office functions find nothing and kill nothing,
//! and they exist so the shared runner code reads the same on both platforms.

use std::time::{Duration, Instant};

/// Executable names of the Office applications Gander automates (Windows only).
pub const OFFICE_EXES: [&str; 3] = ["POWERPNT.EXE", "WINWORD.EXE", "EXCEL.EXE"];

/// Clock ticks per second.
fn ticks_per_sec() -> u64 {
    // SAFETY: plain sysconf query.
    let t = unsafe { libc::sysconf(libc::_SC_CLK_TCK) };
    u64::try_from(t).ok().filter(|&t| t > 0).unwrap_or(100)
}

/// The current time in clock ticks since boot, the unit of [`started_at`].
pub fn now_filetime() -> u64 {
    let mut ts = libc::timespec {
        tv_sec: 0,
        tv_nsec: 0,
    };
    // SAFETY: valid out-pointer.
    unsafe { libc::clock_gettime(libc::CLOCK_BOOTTIME, &mut ts) };
    let tps = ticks_per_sec();
    u64::try_from(ts.tv_sec).unwrap_or(0) * tps
        + u64::try_from(ts.tv_nsec).unwrap_or(0) * tps / 1_000_000_000
}

/// The fields of `/proc/<pid>/stat` after the command name: `[0]` is the state, `[2]` the
/// process group, `[19]` the start time.
fn stat_fields(pid: u32) -> Option<Vec<String>> {
    let stat = std::fs::read_to_string(format!("/proc/{pid}/stat")).ok()?;
    let rest = &stat[stat.rfind(')')? + 1..];
    Some(rest.split_whitespace().map(str::to_owned).collect())
}

/// Every process id currently in `/proc`.
fn all_pids() -> Vec<u32> {
    std::fs::read_dir("/proc")
        .map(|d| {
            d.filter_map(Result::ok)
                .filter_map(|e| e.file_name().to_str()?.parse().ok())
                .collect()
        })
        .unwrap_or_default()
}

/// The file name of a process's executable (`/proc/<pid>/exe`), else its `comm`.
fn image_name(pid: u32) -> Option<String> {
    if let Ok(target) = std::fs::read_link(format!("/proc/{pid}/exe"))
        && let Some(name) = target.file_name()
    {
        let name = name.to_string_lossy();
        // A replaced executable reads "<name> (deleted)".
        return Some(name.trim_end_matches(" (deleted)").to_owned());
    }
    std::fs::read_to_string(format!("/proc/{pid}/comm"))
        .ok()
        .map(|c| c.trim_end().to_owned())
}

/// Process ids of every running process whose executable is named `exe_name` (case-insensitive).
pub fn pids_named(exe_name: &str) -> Vec<u32> {
    all_pids()
        .into_iter()
        .filter(|&pid| image_name(pid).is_some_and(|n| n.eq_ignore_ascii_case(exe_name)))
        .collect()
}

/// Whether any Office application is running right now (never, on Linux).
pub fn any_office_running() -> bool {
    OFFICE_EXES.iter().any(|exe| !pids_named(exe).is_empty())
}

/// Start time of `pid` in clock ticks since boot.
pub fn started_at(pid: u32) -> Option<u64> {
    stat_fields(pid)?.get(19)?.parse().ok()
}

/// Process group of `pid`.
fn group_of(pid: u32) -> Option<u32> {
    stat_fields(pid)?.get(2)?.parse().ok()
}

/// Whether `pid` is a zombie (exited, not yet reaped).
fn is_zombie(pid: u32) -> bool {
    stat_fields(pid).is_some_and(|f| f.first().is_some_and(|s| s == "Z" || s == "X"))
}

/// The command line of `pid`, arguments joined by spaces, if it can be read.
pub fn command_line(pid: u32) -> Option<String> {
    let raw = std::fs::read(format!("/proc/{pid}/cmdline")).ok()?;
    let args: Vec<String> = raw
        .split(|&b| b == 0)
        .filter(|a| !a.is_empty())
        .map(|a| String::from_utf8_lossy(a).into_owned())
        .collect();
    (!args.is_empty()).then(|| args.join(" "))
}

/// Whether `command_line` carries the switch DCOM launches an automation server with.
pub fn is_automation_command_line(command_line: &str) -> bool {
    let lower = command_line.to_ascii_lowercase();
    lower.contains("/automation")
        || lower.contains("-automation")
        || lower.contains("-embedding")
        || lower.contains("/embedding")
}

/// Sends SIGKILL to `pid`. True when the signal was delivered.
fn kill(pid: u32) -> bool {
    let Ok(pid) = libc::pid_t::try_from(pid) else {
        return false;
    };
    // SAFETY: plain kill of a positive pid.
    pid > 0 && unsafe { libc::kill(pid, libc::SIGKILL) } == 0
}

/// Kills `pid` if it is a process named `exe_name` that started at or after `since` (clock
/// ticks). Guards against a recycled process id. Returns whether it was killed.
pub fn kill_if(pid: u32, exe_name: &str, since: u64) -> bool {
    let named = image_name(pid).is_some_and(|n| n.eq_ignore_ascii_case(exe_name));
    if !named || started_at(pid).is_none_or(|t| t < since) {
        return false;
    }
    kill(pid)
}

/// Waits up to `timeout` for `pid` to exit; true when it has (or never existed). A zombie has
/// exited.
pub fn wait_exit(pid: u32, timeout: Duration) -> bool {
    let deadline = Instant::now() + timeout;
    loop {
        if stat_fields(pid).is_none() || is_zombie(pid) {
            return true;
        }
        if Instant::now() >= deadline {
            return false;
        }
        std::thread::sleep(Duration::from_millis(10));
    }
}

/// Lowers `pid` to nice 10 ("the computer, a little"). Best effort.
pub fn set_below_normal(pid: u32) {
    // SAFETY: plain setpriority call.
    unsafe { libc::setpriority(libc::PRIO_PROCESS, pid as libc::id_t, 10) };
}

/// Kills every Office process launched for automation at or after `since` (none on Linux).
pub fn sweep_stray_office(since: u64) -> usize {
    OFFICE_EXES
        .iter()
        .map(|exe| sweep_automation(exe, since))
        .sum()
}

/// Kills every `exe_name` process that carries the automation switch and was started at or
/// after `since`. Returns how many were killed.
pub fn sweep_automation(exe_name: &str, since: u64) -> usize {
    pids_named(exe_name)
        .into_iter()
        .filter(|&pid| {
            let automation = command_line(pid).is_some_and(|c| is_automation_command_line(&c));
            automation && kill_if(pid, exe_name, since)
        })
        .count()
}

/// Live (not zombie) processes whose process group is `pgid`.
pub fn group_members(pgid: u32) -> Vec<u32> {
    all_pids()
        .into_iter()
        .filter(|&pid| group_of(pid) == Some(pgid) && !is_zombie(pid))
        .collect()
}

/// Live processes whose command line contains `marker` (a unique private profile URL, for
/// example) and that started at or after `since`. A process of another user is listed only if
/// its command line is readable, and cannot be killed anyway.
pub fn pids_with_arg(marker: &str, since: u64) -> Vec<u32> {
    if marker.is_empty() {
        return Vec::new();
    }
    let me = std::process::id();
    all_pids()
        .into_iter()
        .filter(|&pid| pid != me)
        .filter(|&pid| command_line(pid).is_some_and(|c| c.contains(marker)))
        .filter(|&pid| started_at(pid).is_some_and(|t| t >= since) && !is_zombie(pid))
        .collect()
}

/// Kills every process [`pids_with_arg`] finds. Returns how many were killed.
pub fn kill_with_arg(marker: &str, since: u64) -> usize {
    pids_with_arg(marker, since)
        .into_iter()
        .filter(|&pid| kill(pid))
        .count()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::process::Command;

    #[test]
    fn automation_switch_is_recognised_case_insensitively() {
        assert!(is_automation_command_line("POWERPNT.EXE /AUTOMATION"));
        assert!(is_automation_command_line("winword.exe -Embedding"));
        assert!(!is_automation_command_line("soffice --headless"));
    }

    #[test]
    fn this_process_is_visible_with_its_start_time_and_command_line() {
        let me = std::process::id();
        let started = started_at(me).expect("start time");
        assert!(started <= now_filetime());
        assert!(command_line(me).is_some());
        assert!(!pids_named(&image_name(me).unwrap()).is_empty());
        assert!(!any_office_running());
        assert_eq!(sweep_stray_office(0), 0);
    }

    #[test]
    fn a_marked_child_is_found_and_killed_but_not_an_older_one() {
        let marker = format!("gander-procs-test-{}", std::process::id());
        // `sh -c` with the marker as $0 so it shows in the command line (the trailing `true`
        // keeps the shell from exec-ing `sleep` in its place).
        let older = Command::new("sh")
            .args(["-c", "sleep 30; true", &format!("{marker}-old")])
            .spawn()
            .unwrap();
        std::thread::sleep(Duration::from_millis(50));
        let since = now_filetime();
        std::thread::sleep(Duration::from_millis(30));
        let mut child = Command::new("sh")
            .args(["-c", "sleep 30; true", &marker])
            .spawn()
            .unwrap();
        // Ticks are coarse (10 ms): the older process may share a tick with `since`.
        let found = pids_with_arg(&marker, since);
        assert!(found.contains(&child.id()), "{found:?}");
        assert!(kill_with_arg(&marker, since) >= 1);
        let status = child.wait().unwrap();
        assert!(!status.success());
        let mut older = older;
        let _ = older.kill();
        let _ = older.wait();
        assert!(pids_with_arg("", 0).is_empty());
    }

    #[test]
    fn kill_if_checks_name_and_start_time() {
        let mut child = Command::new("sleep").arg("30").spawn().unwrap();
        let pid = child.id();
        assert!(!kill_if(pid, "not-sleep", 0));
        assert!(!kill_if(pid, "sleep", now_filetime() + 1000));
        assert!(kill_if(pid, "sleep", 0));
        child.wait().unwrap();
        assert!(wait_exit(pid, Duration::from_secs(1)));
    }
}
