//! Claude Desktop itself: finding Claude.exe, starting a profile's copy, and telling which
//! running processes belong to which profile.
//!
//! Each profile other than the default runs Claude.exe with `--user-data-dir=<its folder>`.
//! Chromium keys its one-copy-at-a-time lock on that folder, so each profile can run beside the
//! others with its own login. `CLAUDE_CONFIG_DIR` gives Claude Code its own config too.
//!
//! Running instances are found by command line rather than remembered, so Peripheral picks up
//! windows that were already open when it starts, and never loses track after a restart.

use std::collections::HashMap;
use std::ffi::OsString;
use std::path::{Path, PathBuf};

use serde::Serialize;
use sysinfo::{Pid, ProcessRefreshKind, ProcessesToUpdate, System, UpdateKind};

use crate::profiles::norm_path;

const DATA_DIR_FLAG: &str = "--user-data-dir=";

#[derive(Serialize, Clone, Debug, Default, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Detected {
    /// Claude.exe, if found.
    pub path: Option<PathBuf>,
    /// "msix" (Microsoft Store / MSIX install), "squirrel" (the older per-user installer) or
    /// "manual" (chosen in Settings).
    pub kind: Option<String>,
    pub version: Option<String>,
    /// Why it wasn't found, in words for the person.
    pub problem: Option<String>,
}

/// Finds Claude.exe: the path chosen in Settings first, then an MSIX install, then the older
/// per-user install.
pub fn detect(manual: Option<&Path>) -> Detected {
    if let Some(p) = manual {
        return if is_claude_exe(p) {
            Detected { path: Some(p.to_path_buf()), kind: Some("manual".into()), version: version_from_path(p), problem: None }
        } else {
            Detected { problem: Some(format!("The Claude.exe chosen in Settings isn't there any more: {}", p.display())), ..Detected::default() }
        };
    }
    if let Some(p) = find_msix() {
        return Detected { version: version_from_path(&p), path: Some(p), kind: Some("msix".into()), problem: None };
    }
    if let Some(p) = find_squirrel() {
        return Detected { version: version_from_path(&p), path: Some(p), kind: Some("squirrel".into()), problem: None };
    }
    Detected { problem: Some("Claude Desktop isn't installed, or Peripheral couldn't find it. Install it from claude.ai/download, or choose Claude.exe in Settings.".into()), ..Detected::default() }
}

fn is_claude_exe(p: &Path) -> bool {
    p.is_file() && p.file_name().and_then(|n| n.to_str()).is_some_and(|n| n.eq_ignore_ascii_case("claude.exe"))
}

/// The MSIX package's folder, asked of PowerShell. The command is fixed: nothing from the
/// webview or a file goes into it.
#[cfg(windows)]
fn find_msix() -> Option<PathBuf> {
    use std::os::windows::process::CommandExt;
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    let out = std::process::Command::new("powershell.exe")
        .args([
            "-NoProfile",
            "-NonInteractive",
            "-Command",
            "Get-AppxPackage -Name '*Claude*' | Where-Object { $_.Publisher -like '*Anthropic*' } | Sort-Object Version -Descending | Select-Object -First 1 -ExpandProperty InstallLocation",
        ])
        .creation_flags(CREATE_NO_WINDOW)
        .output()
        .ok()?;
    let loc = String::from_utf8_lossy(&out.stdout).trim().to_string();
    if loc.is_empty() {
        return None;
    }
    let base = PathBuf::from(loc);
    [base.join("app").join("Claude.exe"), base.join("Claude.exe")].into_iter().find(|p| is_claude_exe(p))
}

#[cfg(not(windows))]
fn find_msix() -> Option<PathBuf> {
    None
}

/// %LOCALAPPDATA%\AnthropicClaude\app-<version>\claude.exe, newest version first.
fn find_squirrel() -> Option<PathBuf> {
    let base = PathBuf::from(std::env::var_os("LOCALAPPDATA")?).join("AnthropicClaude");
    let mut apps: Vec<(Vec<u64>, PathBuf)> = std::fs::read_dir(&base)
        .ok()?
        .flatten()
        .filter_map(|e| {
            let name = e.file_name().to_string_lossy().to_string();
            let v = name.strip_prefix("app-")?;
            let exe = e.path().join("claude.exe");
            is_claude_exe(&exe).then(|| (parse_version(v), exe))
        })
        .collect();
    apps.sort();
    apps.pop().map(|(_, p)| p)
}

fn parse_version(v: &str) -> Vec<u64> {
    v.split('.').map(|n| n.parse().unwrap_or(0)).collect()
}

/// The version in an install path: `Claude_1.2.3.0_x64__hash` or `app-1.2.3`.
pub fn version_from_path(p: &Path) -> Option<String> {
    let s = p.to_string_lossy();
    s.rsplit(['\\', '/']).find_map(|n| {
        let v = n.strip_prefix("app-").or_else(|| n.strip_prefix("Claude_").and_then(|r| r.split('_').next()))?;
        (v.chars().next()?.is_ascii_digit() && v.chars().all(|c| c.is_ascii_digit() || c == '.')).then(|| v.to_string())
    })
}

/// Starts Claude Desktop for a profile. `data_dir` `None` is the default profile: Claude as
/// installed. The child is not waited for: Peripheral finds it again by its command line.
pub fn launch(exe: &Path, data_dir: Option<&Path>, config_dir: Option<&Path>) -> Result<(), String> {
    let mut cmd = std::process::Command::new(exe);
    if let Some(d) = data_dir {
        std::fs::create_dir_all(d).map_err(|e| format!("Couldn't make the profile's data folder: {e}"))?;
        let mut arg = OsString::from(DATA_DIR_FLAG);
        arg.push(d.as_os_str());
        cmd.arg(arg);
    }
    if let Some(c) = config_dir {
        let _ = std::fs::create_dir_all(c);
        cmd.env("CLAUDE_CONFIG_DIR", c);
    } else {
        // The default profile uses Claude Code's usual folder, even if Peripheral was started
        // with CLAUDE_CONFIG_DIR set.
        cmd.env_remove("CLAUDE_CONFIG_DIR");
    }
    if let Some(dir) = exe.parent() {
        cmd.current_dir(dir);
    }
    cmd.spawn().map(drop).map_err(|e| {
        if e.kind() == std::io::ErrorKind::PermissionDenied {
            "Windows wouldn't let Peripheral start Claude from where it's installed. Choose a copy of Claude.exe in Settings.".to_string()
        } else {
            format!("Couldn't start Claude: {e}")
        }
    })
}

/// One running Claude Desktop instance: its main process and every helper sharing its data folder.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Instance {
    /// The normalised `--user-data-dir`, or `None` for Claude as installed.
    pub data_dir: Option<String>,
    /// The data folder as written on the command line.
    pub raw_dir: Option<String>,
    pub main: Option<u32>,
    pub pids: Vec<u32>,
}

/// A process as Peripheral sees it, so grouping can be tested without real processes.
#[derive(Clone, Debug)]
pub struct Proc {
    pub pid: u32,
    pub exe: Option<PathBuf>,
    pub args: Vec<String>,
}

/// Is this the Claude Desktop app (not, for example, the Claude Code CLI, also `claude.exe`)?
pub fn is_desktop(exe: &Path, known: Option<&Path>) -> bool {
    let p = norm_path(&exe.to_string_lossy());
    if known.is_some_and(|k| norm_path(&k.to_string_lossy()) == p) {
        return true;
    }
    let name_ok = p.rsplit('\\').next() == Some("claude.exe");
    name_ok && (p.contains("\\windowsapps\\claude_") || p.contains("\\anthropicclaude\\"))
}

/// Groups Claude Desktop processes into instances by data folder.
pub fn group(procs: &[Proc], known: Option<&Path>) -> Vec<Instance> {
    let mut by_dir: HashMap<Option<String>, Instance> = HashMap::new();
    for p in procs {
        let Some(exe) = &p.exe else { continue };
        if !is_desktop(exe, known) {
            continue;
        }
        let raw = data_dir_arg(&p.args);
        let key = raw.as_deref().map(norm_path);
        let inst = by_dir.entry(key.clone()).or_insert_with(|| Instance { data_dir: key, raw_dir: raw, ..Instance::default() });
        inst.pids.push(p.pid);
        if !p.args.iter().any(|a| a.starts_with("--type=")) {
            inst.main = Some(inst.main.map_or(p.pid, |m| m.min(p.pid)));
        }
    }
    let mut v: Vec<Instance> = by_dir.into_values().filter(|i| i.main.is_some()).collect();
    v.sort_by(|a, b| a.data_dir.cmp(&b.data_dir));
    v
}

/// The value of `--user-data-dir=...` (quotes removed), if given.
pub fn data_dir_arg(args: &[String]) -> Option<String> {
    let mut it = args.iter();
    while let Some(a) = it.next() {
        if let Some(v) = a.strip_prefix(DATA_DIR_FLAG) {
            return Some(v.trim_matches('"').to_string());
        }
        if a == "--user-data-dir" {
            return it.next().map(|v| v.trim_matches('"').to_string());
        }
    }
    None
}

/// Reads the process list. Only executable paths and command lines are fetched.
pub struct Scanner {
    sys: System,
}

impl Scanner {
    pub fn new() -> Self {
        Scanner { sys: System::new() }
    }

    pub fn scan(&mut self, known: Option<&Path>) -> Vec<Instance> {
        self.sys.refresh_processes_specifics(
            ProcessesToUpdate::All,
            true,
            ProcessRefreshKind::nothing().with_exe(UpdateKind::OnlyIfNotSet).with_cmd(UpdateKind::OnlyIfNotSet),
        );
        let procs: Vec<Proc> = self
            .sys
            .processes()
            .iter()
            .filter(|(_, p)| p.name().to_string_lossy().to_ascii_lowercase().starts_with("claude"))
            .map(|(pid, p)| Proc {
                pid: pid.as_u32(),
                exe: p.exe().map(Path::to_path_buf),
                args: p.cmd().iter().map(|a| a.to_string_lossy().to_string()).collect(),
            })
            .collect();
        group(&procs, known)
    }

    /// Ends every process of an instance. Claude keeps nothing unsaved that this loses: its
    /// data is written as it goes, and the data folder is left as it is.
    pub fn kill(&mut self, pids: &[u32]) {
        for pid in pids {
            if let Some(p) = self.sys.process(Pid::from_u32(*pid)) {
                p.kill();
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn proc(pid: u32, exe: &str, args: &[&str]) -> Proc {
        Proc { pid, exe: Some(PathBuf::from(exe)), args: args.iter().map(|s| s.to_string()).collect() }
    }

    const MSIX: &str = "C:\\Program Files\\WindowsApps\\Claude_1.0.3218.0_x64__pzs8sxrjxfjjc\\app\\Claude.exe";

    #[test]
    fn groups_by_data_folder() {
        let procs = vec![
            proc(10, MSIX, &[MSIX]),
            proc(11, MSIX, &[MSIX, "--type=renderer"]),
            proc(20, MSIX, &[MSIX, "--user-data-dir=C:\\Users\\u\\AppData\\Roaming\\Peripheral-work"]),
            proc(21, MSIX, &[MSIX, "--type=gpu-process", "--user-data-dir=c:\\users\\u\\appdata\\roaming\\peripheral-work"]),
            // Only helpers: not an instance (its main process has gone).
            proc(30, MSIX, &[MSIX, "--type=utility", "--user-data-dir=C:\\x"]),
            // The Claude Code CLI is also claude.exe, but not Claude Desktop.
            proc(40, "C:\\Users\\u\\.local\\bin\\claude.exe", &["claude"]),
        ];
        let g = group(&procs, None);
        assert_eq!(g.len(), 2);
        assert_eq!(g[0].data_dir, None);
        assert_eq!(g[0].main, Some(10));
        assert_eq!(g[0].pids, vec![10, 11]);
        assert_eq!(g[1].data_dir.as_deref(), Some("c:\\users\\u\\appdata\\roaming\\peripheral-work"));
        assert_eq!(g[1].main, Some(20));
        assert_eq!(g[1].pids.len(), 2);
    }

    #[test]
    fn data_dir_forms() {
        let a = |v: &[&str]| data_dir_arg(&v.iter().map(|s| s.to_string()).collect::<Vec<_>>());
        assert_eq!(a(&["x", "--user-data-dir=\"C:\\a b\""]).as_deref(), Some("C:\\a b"));
        assert_eq!(a(&["x", "--user-data-dir", "C:\\a"]).as_deref(), Some("C:\\a"));
        assert_eq!(a(&["x"]), None);
    }

    #[test]
    fn desktop_not_cli() {
        assert!(is_desktop(Path::new(MSIX), None));
        assert!(is_desktop(Path::new("C:\\Users\\u\\AppData\\Local\\AnthropicClaude\\app-0.9.0\\claude.exe"), None));
        assert!(!is_desktop(Path::new("C:\\Users\\u\\.local\\bin\\claude.exe"), None));
        assert!(is_desktop(Path::new("D:\\Portable\\Claude.exe"), Some(Path::new("d:/portable/claude.exe"))));
    }

    #[test]
    fn versions() {
        assert_eq!(version_from_path(Path::new(MSIX)).as_deref(), Some("1.0.3218.0"));
        assert_eq!(version_from_path(Path::new("C:\\x\\AnthropicClaude\\app-0.9.3\\claude.exe")).as_deref(), Some("0.9.3"));
        assert_eq!(version_from_path(Path::new("D:\\Claude.exe")), None);
    }
}
