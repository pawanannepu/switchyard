//! Opening a worktree in your editor or a terminal (spec 0018). macOS:
//! apps in `/Applications` and `~/Applications`, opened with `open -a`.

use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::Duration;

use sy_adapter_api::ProbeOutcome;

use crate::agents::process::run_capped;

/// What kind of app it is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AppKind {
    /// A code editor or IDE.
    Editor,
    /// A terminal.
    Terminal,
}

/// A detected app.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct App {
    /// A stable id, such as `vscode`.
    pub id: &'static str,
    /// Its name.
    pub name: &'static str,
    /// Its `.app` bundle path.
    pub path: String,
    /// Editor or terminal.
    pub kind: AppKind,
}

/// Known apps: (id, name, bundle file name, kind).
const KNOWN: &[(&str, &str, &str, AppKind)] = &[
    (
        "vscode",
        "Visual Studio Code",
        "Visual Studio Code.app",
        AppKind::Editor,
    ),
    ("cursor", "Cursor", "Cursor.app", AppKind::Editor),
    ("zed", "Zed", "Zed.app", AppKind::Editor),
    ("windsurf", "Windsurf", "Windsurf.app", AppKind::Editor),
    (
        "sublime",
        "Sublime Text",
        "Sublime Text.app",
        AppKind::Editor,
    ),
    (
        "intellij",
        "IntelliJ IDEA",
        "IntelliJ IDEA.app",
        AppKind::Editor,
    ),
    (
        "intellij-ce",
        "IntelliJ IDEA CE",
        "IntelliJ IDEA CE.app",
        AppKind::Editor,
    ),
    ("webstorm", "WebStorm", "WebStorm.app", AppKind::Editor),
    ("pycharm", "PyCharm", "PyCharm.app", AppKind::Editor),
    ("goland", "GoLand", "GoLand.app", AppKind::Editor),
    ("rustrover", "RustRover", "RustRover.app", AppKind::Editor),
    ("fleet", "Fleet", "Fleet.app", AppKind::Editor),
    ("nova", "Nova", "Nova.app", AppKind::Editor),
    ("xcode", "Xcode", "Xcode.app", AppKind::Editor),
    ("bbedit", "BBEdit", "BBEdit.app", AppKind::Editor),
    (
        "terminal",
        "Terminal",
        "Utilities/Terminal.app",
        AppKind::Terminal,
    ),
    ("iterm", "iTerm", "iTerm.app", AppKind::Terminal),
    ("ghostty", "Ghostty", "Ghostty.app", AppKind::Terminal),
    ("warp", "Warp", "Warp.app", AppKind::Terminal),
    ("wezterm", "WezTerm", "WezTerm.app", AppKind::Terminal),
    ("alacritty", "Alacritty", "Alacritty.app", AppKind::Terminal),
    ("kitty", "kitty", "kitty.app", AppKind::Terminal),
];

fn roots() -> Vec<PathBuf> {
    let mut roots = vec![
        PathBuf::from("/Applications"),
        PathBuf::from("/System/Applications"),
    ];
    if let Some(home) = std::env::var_os("HOME") {
        roots.push(PathBuf::from(home).join("Applications"));
    }
    roots
}

/// Linux commands: (id, name, command, kind, working directory flag).
/// An empty flag means the directory is the last argument; `-` means only
/// the process's current directory is set.
const LINUX: &[(&str, &str, &str, AppKind, &str)] = &[
    ("vscode", "Visual Studio Code", "code", AppKind::Editor, ""),
    ("cursor", "Cursor", "cursor", AppKind::Editor, ""),
    ("zed", "Zed", "zed", AppKind::Editor, ""),
    ("windsurf", "Windsurf", "windsurf", AppKind::Editor, ""),
    ("sublime", "Sublime Text", "subl", AppKind::Editor, ""),
    ("intellij", "IntelliJ IDEA", "idea", AppKind::Editor, ""),
    ("webstorm", "WebStorm", "webstorm", AppKind::Editor, ""),
    ("pycharm", "PyCharm", "pycharm", AppKind::Editor, ""),
    ("goland", "GoLand", "goland", AppKind::Editor, ""),
    ("rustrover", "RustRover", "rustrover", AppKind::Editor, ""),
    (
        "gnome-terminal",
        "GNOME Terminal",
        "gnome-terminal",
        AppKind::Terminal,
        "--working-directory=",
    ),
    (
        "konsole",
        "Konsole",
        "konsole",
        AppKind::Terminal,
        "--workdir",
    ),
    (
        "xfce4-terminal",
        "Xfce Terminal",
        "xfce4-terminal",
        AppKind::Terminal,
        "--working-directory=",
    ),
    ("kitty", "kitty", "kitty", AppKind::Terminal, "--directory"),
    (
        "alacritty",
        "Alacritty",
        "alacritty",
        AppKind::Terminal,
        "--working-directory",
    ),
    (
        "wezterm",
        "WezTerm",
        "wezterm",
        AppKind::Terminal,
        "start --cwd",
    ),
    (
        "foot",
        "foot",
        "foot",
        AppKind::Terminal,
        "--working-directory=",
    ),
    (
        "ghostty",
        "Ghostty",
        "ghostty",
        AppKind::Terminal,
        "--working-directory=",
    ),
    ("xterm", "XTerm", "xterm", AppKind::Terminal, "-"),
];

fn on_path(command: &str) -> Option<String> {
    let path = std::env::var("PATH").unwrap_or_else(|_| "/usr/local/bin:/usr/bin:/bin".into());
    crate::agents::resolve_on_path(&path, command)
}

/// Every known app installed here.
pub fn detect() -> Vec<App> {
    if cfg!(target_os = "linux") {
        return LINUX
            .iter()
            .filter_map(|(id, name, command, kind, _)| {
                on_path(command).map(|path| App {
                    id,
                    name,
                    path,
                    kind: *kind,
                })
            })
            .collect();
    }
    if !cfg!(target_os = "macos") {
        return Vec::new();
    }
    let roots = roots();
    KNOWN
        .iter()
        .filter_map(|(id, name, bundle, kind)| {
            roots
                .iter()
                .map(|r| r.join(bundle))
                .find(|p| p.is_dir())
                .map(|p| App {
                    id,
                    name,
                    path: p.to_string_lossy().into_owned(),
                    kind: *kind,
                })
        })
        .collect()
}

/// Open `dir` in a detected app. Refuses anything not detected.
pub fn open(app_id: &str, dir: &str) -> Result<(), String> {
    let app = detect()
        .into_iter()
        .find(|a| a.id == app_id)
        .ok_or_else(|| format!("{app_id} isn't installed"))?;
    if !Path::new(dir).is_dir() {
        return Err("the worktree folder doesn't exist".into());
    }
    if cfg!(target_os = "linux") {
        let flag = LINUX.iter().find(|l| l.0 == app.id).map_or("", |l| l.4);
        let mut cmd = Command::new(&app.path);
        match flag {
            "" => {
                cmd.arg(dir);
            }
            "-" => {}
            f if f.ends_with('=') => {
                cmd.arg(format!("{f}{dir}"));
            }
            f => {
                cmd.args(f.split(' ')).arg(dir);
            }
        }
        use std::os::unix::process::CommandExt;
        cmd.current_dir(dir)
            .stdin(std::process::Stdio::null())
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .process_group(0);
        return cmd
            .spawn()
            .map(|_| ())
            .map_err(|e| format!("could not start {}: {e}", app.name));
    }
    let mut cmd = Command::new("/usr/bin/open");
    cmd.args(["-a", &app.path, dir]);
    match run_capped(cmd, Duration::from_secs(10), 4096).outcome {
        ProbeOutcome::Exited(e) if e.code == Some(0) => Ok(()),
        ProbeOutcome::Exited(e) => Err(format!("open exited with {:?}", e.code)),
        other => Err(format!("could not run open: {other:?}")),
    }
}
