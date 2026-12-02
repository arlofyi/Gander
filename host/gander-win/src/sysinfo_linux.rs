// SPDX-License-Identifier: Apache-2.0
//! Host facts for `GET /v1/me` and the pairing response (WP-14), Linux.

/// `PRETTY_NAME` (else `NAME` and `VERSION_ID`) from an os-release file's text.
pub fn pretty_name(os_release: &str) -> Option<String> {
    let mut fields = std::collections::HashMap::new();
    for line in os_release.lines() {
        let line = line.trim();
        if line.starts_with('#') {
            continue;
        }
        let Some((key, value)) = line.split_once('=') else {
            continue;
        };
        fields.insert(key.trim(), unquote(value.trim()));
    }
    let clean = |s: &String| -> Option<String> {
        let s: String = s.chars().filter(|c| !c.is_control()).collect();
        let s = s.trim();
        (!s.is_empty()).then(|| s.chars().take(80).collect())
    };
    if let Some(p) = fields.get("PRETTY_NAME").and_then(clean) {
        return Some(p);
    }
    let name = fields.get("NAME").and_then(clean)?;
    Some(match fields.get("VERSION_ID").and_then(clean) {
        Some(v) => format!("{name} {v}"),
        None => name,
    })
}

/// Removes shell-style quotes and backslash escapes (os-release(5)).
fn unquote(v: &str) -> String {
    let inner = if v.len() >= 2
        && ((v.starts_with('"') && v.ends_with('"')) || (v.starts_with('\'') && v.ends_with('\'')))
    {
        &v[1..v.len() - 1]
    } else {
        v
    };
    let mut out = String::with_capacity(inner.len());
    let mut chars = inner.chars();
    while let Some(c) = chars.next() {
        if c == '\\' {
            if let Some(n) = chars.next() {
                out.push(n);
            }
        } else {
            out.push(c);
        }
    }
    out
}

/// The kernel release (`uname -r`).
pub fn kernel_release() -> String {
    rustix::system::uname()
        .release()
        .to_string_lossy()
        .into_owned()
}

/// The distribution and kernel, for example `Ubuntu 26.04 LTS (Linux 7.0.0-44-generic)`.
/// Read from `/etc/os-release` (then `/usr/lib/os-release`) and `uname`. Falls back to
/// `Linux <release>`; empty only if even the kernel release is unknown.
pub fn os_version() -> String {
    let distro = ["/etc/os-release", "/usr/lib/os-release"]
        .iter()
        .find_map(|p| std::fs::read_to_string(p).ok())
        .and_then(|t| pretty_name(&t));
    let kernel = kernel_release();
    match (distro, kernel.is_empty()) {
        (Some(d), false) => format!("{d} (Linux {kernel})"),
        (Some(d), true) => d,
        (None, false) => format!("Linux {kernel}"),
        (None, true) => String::new(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn os_release_parsing() {
        let ubuntu = "PRETTY_NAME=\"Ubuntu 26.04 LTS\"\nNAME=\"Ubuntu\"\nVERSION_ID=\"26.04\"\n";
        assert_eq!(pretty_name(ubuntu).as_deref(), Some("Ubuntu 26.04 LTS"));
        let no_pretty = "# comment\nNAME=Fedora\nVERSION_ID=43\n";
        assert_eq!(pretty_name(no_pretty).as_deref(), Some("Fedora 43"));
        assert_eq!(
            pretty_name("NAME='Arch Linux'\n").as_deref(),
            Some("Arch Linux")
        );
        assert_eq!(
            pretty_name("PRETTY_NAME=\"Say \\\"hi\\\"\"\n").as_deref(),
            Some("Say \"hi\"")
        );
        assert_eq!(pretty_name("PRETTY_NAME=\"\"\n"), None);
        assert_eq!(pretty_name("garbage\n"), None);
        let long = format!("PRETTY_NAME=\"{}\x1b\"\n", "x".repeat(200));
        assert_eq!(pretty_name(&long).unwrap().len(), 80);
    }

    #[test]
    fn version_names_the_kernel() {
        let v = os_version();
        eprintln!("Linux os_version on this machine: {v}");
        assert!(v.contains(&kernel_release()), "{v}");
        assert!(!kernel_release().is_empty());
    }
}
