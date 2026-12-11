//! `MacSandbox`: sy-core's `Sandbox` port on macOS `sandbox-exec` (spec 0010).
//!
//! The profile allows everything except file writes, then allows writes
//! only under the policy's directories, its file prefixes, and the temp and
//! cache locations every program needs. Paths are canonical and escaped; a
//! path that can't be written into the profile is left out, never widened.

use std::path::Path;

use sy_core::agents::ports::{Sandbox, SandboxPolicy, SpawnRequest};

/// The sandbox launcher.
pub const SANDBOX_EXEC: &str = "/usr/bin/sandbox-exec";

/// macOS `sandbox-exec`.
#[derive(Debug, Default, Clone, Copy)]
pub struct MacSandbox;

impl MacSandbox {
    /// The sandbox, when `sandbox-exec` exists on this machine.
    pub fn detect() -> Option<Self> {
        (cfg!(target_os = "macos") && Path::new(SANDBOX_EXEC).is_file()).then_some(Self)
    }
}

/// A path as an SBPL string literal, or `None` if it holds characters the
/// literal can't carry safely.
fn literal(path: &str) -> Option<String> {
    if path.is_empty() || !path.starts_with('/') || path.chars().any(|c| c.is_control()) {
        return None;
    }
    Some(format!(
        "\"{}\"",
        path.replace('\\', "\\\\").replace('"', "\\\"")
    ))
}

/// A path's canonical form when it exists, else the path as given (a dir
/// the agent creates later is still allowed by its intended name).
fn canonical(path: &str) -> String {
    std::fs::canonicalize(path)
        .map_or_else(|_| path.to_owned(), |p| p.to_string_lossy().into_owned())
}

/// A regex literal matching paths that start with `prefix`.
fn prefix_regex(prefix: &str) -> Option<String> {
    if prefix.is_empty()
        || !prefix.starts_with('/')
        || prefix.chars().any(|c| c.is_control() || c == '"')
    {
        return None;
    }
    let mut out = String::from("#\"^");
    for c in prefix.chars() {
        if "\\.^$|?*+()[]{}/".contains(c) {
            out.push('\\');
        }
        out.push(c);
    }
    out.push('"');
    Some(out)
}

/// The SBPL profile for a policy.
pub fn profile(policy: &SandboxPolicy, home: Option<&str>) -> String {
    let mut dirs: Vec<String> = policy.writable.iter().map(|p| canonical(p)).collect();
    dirs.extend(["/private/tmp", "/private/var/folders", "/dev"].map(str::to_owned));
    if let Some(home) = home {
        for rel in [
            "Library/Caches",
            "Library/Logs",
            "Library/Application Support/Claude",
            "Library/pnpm",
        ] {
            dirs.push(format!("{home}/{rel}"));
        }
    }
    dirs.sort();
    dirs.dedup();
    let mut rules: Vec<String> = dirs
        .iter()
        .filter_map(|d| literal(d).map(|l| format!("  (subpath {l})")))
        .collect();
    rules.extend(
        policy
            .writable_prefixes
            .iter()
            .filter_map(|p| prefix_regex(p).map(|r| format!("  (regex {r})"))),
    );
    format!(
        "(version 1)\n(allow default)\n(deny file-write*)\n(allow file-write*\n{}\n)\n",
        rules.join("\n")
    )
}

impl Sandbox for MacSandbox {
    fn kind(&self) -> &'static str {
        "sandbox-exec"
    }

    fn wrap(&self, spawn: SpawnRequest, policy: &SandboxPolicy) -> SpawnRequest {
        let home = spawn
            .env
            .iter()
            .find(|(k, _)| k == "HOME")
            .map(|(_, v)| v.clone())
            .or_else(|| std::env::var("HOME").ok());
        let profile = profile(policy, home.as_deref());
        let mut args = vec!["-p".to_owned(), profile, spawn.program];
        args.extend(spawn.args);
        SpawnRequest {
            program: SANDBOX_EXEC.to_owned(),
            args,
            ..spawn
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_profile_should_deny_writes_then_allow_only_the_policy() {
        let p = profile(
            &SandboxPolicy {
                writable: vec!["/w/my \"tree\"".into()],
                writable_prefixes: vec!["/h/.claude.json".into()],
            },
            Some("/h"),
        );
        assert!(p.contains("(deny file-write*)"));
        assert!(p.contains("(subpath \"/w/my \\\"tree\\\"\")"));
        assert!(p.contains("(regex #\"^\\/h\\/\\.claude\\.json\")"));
    }

    #[test]
    fn relative_or_control_paths_should_be_left_out() {
        assert_eq!(literal("rel/path"), None);
        assert_eq!(literal("/a\nb"), None);
    }
}

/// Linux bubblewrap (spec 0030, AC-1).
#[derive(Debug, Clone)]
pub struct BwrapSandbox {
    program: String,
}

impl BwrapSandbox {
    /// The sandbox, when `bwrap` is installed and can create a sandbox here.
    pub fn detect() -> Option<Self> {
        if !cfg!(target_os = "linux") {
            return None;
        }
        let program = ["/usr/bin/bwrap", "/bin/bwrap", "/usr/local/bin/bwrap"]
            .into_iter()
            .find(|p| Path::new(p).is_file())?
            .to_owned();
        let works = std::process::Command::new(&program)
            .args(["--ro-bind", "/", "/", "--dev-bind", "/dev", "/dev", "true"])
            .stdin(std::process::Stdio::null())
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .status()
            .is_ok_and(|s| s.success());
        works.then_some(Self { program })
    }
}

impl Sandbox for BwrapSandbox {
    fn kind(&self) -> &'static str {
        "bubblewrap"
    }

    fn wrap(&self, spawn: SpawnRequest, policy: &SandboxPolicy) -> SpawnRequest {
        let mut args: Vec<String> = [
            "--die-with-parent",
            "--ro-bind",
            "/",
            "/",
            "--dev-bind",
            "/dev",
            "/dev",
            "--proc",
            "/proc",
            "--bind",
            "/tmp",
            "/tmp",
        ]
        .map(str::to_owned)
        .to_vec();
        let mut paths: Vec<String> = policy
            .writable
            .iter()
            .chain(policy.writable_prefixes.iter())
            .map(|p| canonical(p))
            .filter(|p| p.starts_with('/') && Path::new(p).exists())
            .collect();
        if let Ok(runtime) = std::env::var("XDG_RUNTIME_DIR") {
            paths.push(runtime);
        }
        paths.sort();
        paths.dedup();
        for p in paths {
            args.extend(["--bind".to_owned(), p.clone(), p]);
        }
        args.push("--".to_owned());
        args.push(spawn.program);
        args.extend(spawn.args);
        SpawnRequest {
            program: self.program.clone(),
            args,
            ..spawn
        }
    }
}
