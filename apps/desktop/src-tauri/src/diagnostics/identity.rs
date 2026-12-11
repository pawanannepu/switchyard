//! Masks your home folder, username and host names in a bundle (spec 0005,
//! AC-14). Repo paths below `~`, project and branch names stay readable.

use std::path::Path;
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

use sy_log::MaskCounts;

/// How long `scutil` and `sw_vers` get.
const COMMAND_TIMEOUT: Duration = Duration::from_secs(2);
/// A username shorter than this is masked only through the home path.
const MIN_USER_CHARS: usize = 3;

/// The values masked in a bundle, found once per prepare.
#[derive(Debug, Clone, Default)]
pub struct Identity {
    /// The home dir as given, and its real path (longest first).
    homes: Vec<String>,
    /// Usernames of 3 or more characters.
    users: Vec<String>,
    /// Host names (longest first).
    hosts: Vec<String>,
}

impl Identity {
    /// Your home dir, username and host names, from this Mac.
    pub fn detect() -> Self {
        let home = dirs::home_dir();
        let real = home.as_deref().and_then(|h| std::fs::canonicalize(h).ok());
        let mut users = Vec::new();
        if let Some(name) = home
            .as_deref()
            .and_then(Path::file_name)
            .and_then(|n| n.to_str())
        {
            users.push(name.to_owned());
        }
        if let Ok(user) = std::env::var("USER") {
            users.push(user);
        }
        let mut hosts = Vec::new();
        if let Some(node) = nodename() {
            if let Some((first, _)) = node.split_once('.') {
                hosts.push(first.to_owned());
            }
            hosts.push(node);
        }
        for key in ["ComputerName", "LocalHostName"] {
            if let Some(name) = run_with_timeout("scutil", &["--get", key]) {
                hosts.push(name);
            }
        }
        Self::new(
            [home, real]
                .into_iter()
                .flatten()
                .map(|p| p.display().to_string())
                .collect(),
            users,
            hosts,
        )
    }

    /// An identity of exactly these values (tests).
    pub fn new(homes: Vec<String>, users: Vec<String>, hosts: Vec<String>) -> Self {
        let tidy = |mut v: Vec<String>, min: usize| {
            v.retain(|s| s.chars().count() >= min);
            v.sort_by(|a, b| b.len().cmp(&a.len()).then_with(|| a.cmp(b)));
            v.dedup();
            v
        };
        Self {
            homes: tidy(homes, 2),
            users: tidy(users, MIN_USER_CHARS),
            hosts: tidy(hosts, 1),
        }
    }

    /// Mask `text`: home paths to `~`, then usernames to `<user>`, then host
    /// names to `<host>`, counting each mask under its kind.
    pub fn mask(&self, text: &str, counts: &mut MaskCounts) -> String {
        let mut out = text.to_owned();
        for home in &self.homes {
            out = replace_ascii_case_insensitive(&out, home, "~", counts, "home");
        }
        for user in &self.users {
            out = replace_token(&out, user, "<user>", counts, "user");
        }
        for host in &self.hosts {
            out = replace_token(&out, host, "<host>", counts, "host");
        }
        out
    }
}

/// Replace every occurrence of `needle`, ignoring ASCII case (APFS is case
/// insensitive). ASCII lowercasing keeps byte offsets, so they line up.
fn replace_ascii_case_insensitive(
    text: &str,
    needle: &str,
    with: &str,
    counts: &mut MaskCounts,
    kind: &'static str,
) -> String {
    let hay = text.to_ascii_lowercase();
    let low = needle.to_ascii_lowercase();
    let mut out = String::with_capacity(text.len());
    let mut at = 0;
    for (start, _) in hay.match_indices(&low) {
        if start < at || !text.is_char_boundary(start) {
            continue;
        }
        out.push_str(text.get(at..start).unwrap_or_default());
        out.push_str(with);
        at = start + needle.len();
        *counts.entry(kind).or_default() += 1;
    }
    out.push_str(text.get(at..).unwrap_or_default());
    out
}

fn is_word(c: char) -> bool {
    c.is_ascii_alphanumeric() || c == '_'
}

/// Replace `needle` where it stands as a whole token:
/// `(?<![A-Za-z0-9_])needle(?![A-Za-z0-9_])`, case sensitive.
fn replace_token(
    text: &str,
    needle: &str,
    with: &str,
    counts: &mut MaskCounts,
    kind: &'static str,
) -> String {
    let mut out = String::with_capacity(text.len());
    let mut at = 0;
    for (start, _) in text.match_indices(needle) {
        if start < at {
            continue;
        }
        let end = start + needle.len();
        let before = text.get(..start).and_then(|s| s.chars().next_back());
        let after = text.get(end..).and_then(|s| s.chars().next());
        if before.is_some_and(is_word) || after.is_some_and(is_word) {
            continue;
        }
        out.push_str(text.get(at..start).unwrap_or_default());
        out.push_str(with);
        at = end;
        *counts.entry(kind).or_default() += 1;
    }
    out.push_str(text.get(at..).unwrap_or_default());
    out
}

#[cfg(unix)]
fn nodename() -> Option<String> {
    let uname = rustix::system::uname();
    let node = uname.nodename().to_str().ok()?.trim().to_owned();
    (!node.is_empty()).then_some(node)
}

#[cfg(not(unix))]
fn nodename() -> Option<String> {
    None
}

/// Run `program args` (an argument array, never a shell) and return its
/// trimmed stdout, or `None` on failure or after 2 s.
pub fn run_with_timeout(program: &str, args: &[&str]) -> Option<String> {
    let mut child = Command::new(program)
        .args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .ok()?;
    let deadline = Instant::now() + COMMAND_TIMEOUT;
    loop {
        match child.try_wait() {
            Ok(Some(status)) if status.success() => break,
            Ok(Some(_)) | Err(_) => return None,
            Ok(None) if Instant::now() >= deadline => {
                let _ = child.kill();
                let _ = child.wait();
                return None;
            }
            Ok(None) => std::thread::sleep(Duration::from_millis(20)),
        }
    }
    let mut text = String::new();
    std::io::Read::read_to_string(&mut child.stdout.take()?, &mut text).ok()?;
    let text = text.trim().to_owned();
    (!text.is_empty()).then_some(text)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn mask(id: &Identity, text: &str) -> (String, MaskCounts) {
        let mut counts = MaskCounts::new();
        (id.mask(text, &mut counts), counts)
    }

    #[test]
    fn home_user_and_host_should_be_masked_and_repo_paths_kept() {
        let id = Identity::new(
            vec!["/Users/alice".into()],
            vec!["alice".into()],
            vec!["alices-mbp".into()],
        );
        let (out, counts) = mask(
            &id,
            "path=/USERS/Alice/code/switchyard user=alice host=alices-mbp.local malice",
        );
        assert_eq!(
            out,
            "path=~/code/switchyard user=<user> host=<host>.local malice"
        );
        assert_eq!((counts["home"], counts["user"], counts["host"]), (1, 1, 1));
    }

    #[test]
    fn two_character_user_should_be_masked_only_through_the_home_path() {
        let id = Identity::new(vec!["/Users/al".into()], vec!["al".into()], vec![]);
        let (out, _) = mask(&id, "/Users/al/x by al");
        assert_eq!(out, "~/x by al");
    }
}
