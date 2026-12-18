//! Files and processes around a profile: MCP server config, folder sizes, Peripheral's data
//! folders in %APPDATA%, and a terminal set up for a profile's Claude Code.

use std::path::{Path, PathBuf};

use serde_json::Value;

use crate::profiles;

/// Claude Desktop's settings file in its data folder, which holds `mcpServers`.
pub const MCP_FILE: &str = "claude_desktop_config.json";
const MAX_MCP_BYTES: usize = 1_000_000;

/// %APPDATA% (the roaming app-data folder).
pub fn roaming_dir() -> Option<PathBuf> {
    std::env::var_os("APPDATA").map(PathBuf::from).filter(|p| p.is_absolute())
}

/// Where Claude Desktop keeps the default profile's data: %APPDATA%\Claude.
pub fn default_data_dir(roaming: &Path) -> PathBuf {
    roaming.join("Claude")
}

/// The config file's text, or an empty config when there is none yet.
pub fn read_mcp(path: &Path) -> Result<String, String> {
    match std::fs::read(path) {
        Ok(b) if b.len() > MAX_MCP_BYTES => Err("That config file is too big to edit here.".into()),
        Ok(b) => Ok(String::from_utf8_lossy(&b).into_owned()),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok("{\n  \"mcpServers\": {}\n}\n".into()),
        Err(e) => Err(format!("Couldn't read the config: {e}")),
    }
}

/// Checks a config: a JSON object whose `mcpServers`, if present, maps names to servers that each
/// have a `command` (local) or a `url` (remote). Returns the first problem in words.
pub fn check_mcp(text: &str) -> Result<Value, String> {
    if text.len() > MAX_MCP_BYTES {
        return Err("That config is too big.".into());
    }
    let v: Value = serde_json::from_str(text).map_err(|e| format!("This isn't valid JSON: {e}"))?;
    let obj = v.as_object().ok_or("The config has to be a JSON object: { … }.")?;
    if let Some(servers) = obj.get("mcpServers") {
        let servers = servers.as_object().ok_or("\"mcpServers\" has to be an object of named servers.")?;
        for (name, s) in servers {
            let s = s.as_object().ok_or_else(|| format!("Server \"{name}\" has to be an object."))?;
            let command = s.get("command").map(|c| c.as_str().is_some_and(|c| !c.trim().is_empty()));
            let url = s.get("url").map(|u| u.as_str().is_some_and(|u| u.starts_with("http://") || u.starts_with("https://")));
            match (command, url) {
                (Some(false), _) => return Err(format!("Server \"{name}\": \"command\" has to be a non-empty string.")),
                (_, Some(false)) => return Err(format!("Server \"{name}\": \"url\" has to start with http:// or https://.")),
                (None, None) => return Err(format!("Server \"{name}\" needs a \"command\" or a \"url\".")),
                _ => {}
            }
            if let Some(a) = s.get("args") {
                if !a.as_array().is_some_and(|a| a.iter().all(Value::is_string)) {
                    return Err(format!("Server \"{name}\": \"args\" has to be a list of strings."));
                }
            }
            if let Some(e) = s.get("env") {
                if !e.as_object().is_some_and(|e| e.values().all(Value::is_string)) {
                    return Err(format!("Server \"{name}\": \"env\" has to map names to strings."));
                }
            }
        }
    }
    Ok(v)
}

/// Saves a checked config, keeping the previous file as `.bak`.
pub fn write_mcp(path: &Path, text: &str) -> Result<(), String> {
    let v = check_mcp(text)?;
    if let Some(d) = path.parent() {
        std::fs::create_dir_all(d).map_err(|e| e.to_string())?;
    }
    if path.exists() {
        let _ = std::fs::copy(path, path.with_extension("json.bak"));
    }
    let tmp = path.with_extension("json.tmp");
    let mut out = serde_json::to_string_pretty(&v).map_err(|e| e.to_string())?;
    out.push('\n');
    std::fs::write(&tmp, out).map_err(|e| format!("Couldn't save the config: {e}"))?;
    std::fs::rename(&tmp, path).map_err(|e| format!("Couldn't save the config: {e}"))
}

/// Copies only `mcpServers` from one profile's config into another's: never a login or any other
/// setting. Nothing to copy is not an error.
pub fn copy_mcp(from: &Path, to: &Path) -> Result<(), String> {
    let Ok(text) = std::fs::read_to_string(from) else { return Ok(()) };
    let Ok(src) = check_mcp(&text) else { return Err("The other profile's MCP config isn't valid, so nothing was copied.".into()) };
    let Some(servers) = src.get("mcpServers").cloned() else { return Ok(()) };
    let mut dst = std::fs::read_to_string(to).ok().and_then(|t| serde_json::from_str::<Value>(&t).ok()).and_then(|v| v.as_object().cloned()).unwrap_or_default();
    dst.insert("mcpServers".into(), servers);
    write_mcp(to, &serde_json::to_string(&Value::Object(dst)).map_err(|e| e.to_string())?)
}

/// The size of everything in a folder, not following links or junctions.
pub fn dir_size(dir: &Path) -> u64 {
    let mut total = 0u64;
    let mut stack = vec![dir.to_path_buf()];
    let mut seen = 0usize;
    while let Some(d) = stack.pop() {
        let Ok(rd) = std::fs::read_dir(&d) else { continue };
        for e in rd.flatten() {
            seen += 1;
            if seen > 2_000_000 {
                return total;
            }
            let Ok(m) = e.metadata() else { continue };
            let ft = m.file_type();
            if ft.is_symlink() || is_reparse(&m) {
                continue;
            }
            if ft.is_dir() {
                stack.push(e.path());
            } else {
                total += m.len();
            }
        }
    }
    total
}

#[cfg(windows)]
fn is_reparse(m: &std::fs::Metadata) -> bool {
    use std::os::windows::fs::MetadataExt;
    m.file_attributes() & 0x400 != 0
}

#[cfg(not(windows))]
fn is_reparse(_m: &std::fs::Metadata) -> bool {
    false
}

/// Real folders (not links) in %APPDATA% with Peripheral's prefix.
pub fn our_folders(roaming: &Path) -> Vec<PathBuf> {
    let Ok(rd) = std::fs::read_dir(roaming) else { return Vec::new() };
    let mut v: Vec<PathBuf> = rd
        .flatten()
        .filter(|e| e.metadata().is_ok_and(|m| m.is_dir() && !m.file_type().is_symlink() && !is_reparse(&m)))
        .map(|e| e.path())
        .filter(|p| profiles::is_our_folder(p, roaming))
        .collect();
    v.sort();
    v
}

/// Opens PowerShell in a new console with the profile's `CLAUDE_CONFIG_DIR`, so `claude` there
/// signs in and keeps settings as that profile. The profile name reaches the window title only
/// through an environment variable, never as part of a command line.
#[cfg(windows)]
pub fn open_terminal(name: &str, config_dir: Option<&Path>, home: &Path) -> Result<(), String> {
    use std::os::windows::process::CommandExt;
    const CREATE_NEW_CONSOLE: u32 = 0x0000_0010;
    let mut cmd = std::process::Command::new("powershell.exe");
    cmd.args(["-NoExit", "-NoLogo", "-Command", "$Host.UI.RawUI.WindowTitle = 'Claude Code - ' + $env:PERIPHERAL_PROFILE"])
        .env("PERIPHERAL_PROFILE", name)
        .current_dir(home)
        .creation_flags(CREATE_NEW_CONSOLE);
    match config_dir {
        Some(c) => {
            std::fs::create_dir_all(c).map_err(|e| e.to_string())?;
            cmd.env("CLAUDE_CONFIG_DIR", c);
        }
        None => {
            cmd.env_remove("CLAUDE_CONFIG_DIR");
        }
    }
    cmd.spawn().map(drop).map_err(|e| format!("Couldn't open a terminal: {e}"))
}

#[cfg(not(windows))]
pub fn open_terminal(_name: &str, _config_dir: Option<&Path>, _home: &Path) -> Result<(), String> {
    Err("Opening a terminal is only built for Windows so far.".into())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mcp_checks() {
        assert!(check_mcp("{}").is_ok());
        assert!(check_mcp("[]").is_err());
        assert!(check_mcp("{\"mcpServers\": []}").is_err());
        assert!(check_mcp(r#"{"mcpServers": {"fs": {"command": "npx", "args": ["-y", "x"]}}}"#).is_ok());
        assert!(check_mcp(r#"{"mcpServers": {"r": {"url": "https://example.com/mcp"}}}"#).is_ok());
        assert!(check_mcp(r#"{"mcpServers": {"r": {"url": "file:///x"}}}"#).is_err());
        assert!(check_mcp(r#"{"mcpServers": {"fs": {"args": []}}}"#).is_err());
        assert!(check_mcp(r#"{"mcpServers": {"fs": {"command": "x", "args": [1]}}}"#).is_err());
        assert!(check_mcp(r#"{"mcpServers": {"fs": {"command": "x", "env": {"A": 1}}}}"#).is_err());
        assert!(check_mcp("{oops").unwrap_err().starts_with("This isn't valid JSON"));
    }

    #[test]
    fn copy_takes_only_servers() {
        let t = tempfile::tempdir().unwrap();
        let from = t.path().join("a").join(MCP_FILE);
        let to = t.path().join("b").join(MCP_FILE);
        std::fs::create_dir_all(from.parent().unwrap()).unwrap();
        std::fs::write(&from, r#"{"mcpServers": {"fs": {"command": "npx"}}, "secretThing": "token"}"#).unwrap();
        copy_mcp(&from, &to).unwrap();
        let v: Value = serde_json::from_str(&std::fs::read_to_string(&to).unwrap()).unwrap();
        assert!(v.get("secretThing").is_none());
        assert_eq!(v["mcpServers"]["fs"]["command"], "npx");
        // Nothing to copy from: fine, nothing written.
        copy_mcp(&t.path().join("none.json"), &t.path().join("c").join(MCP_FILE)).unwrap();
        assert!(!t.path().join("c").exists());
    }

    #[test]
    fn write_keeps_backup_and_missing_reads_empty() {
        let t = tempfile::tempdir().unwrap();
        let f = t.path().join(MCP_FILE);
        assert!(read_mcp(&f).unwrap().contains("mcpServers"));
        write_mcp(&f, "{}").unwrap();
        write_mcp(&f, r#"{"mcpServers": {}}"#).unwrap();
        assert!(t.path().join("claude_desktop_config.json.bak").exists());
        assert!(write_mcp(&f, "nope").is_err());
        assert!(read_mcp(&f).unwrap().contains("mcpServers"));
    }

    #[test]
    fn sizes_and_folders() {
        let t = tempfile::tempdir().unwrap();
        let a = t.path().join("Peripheral-a");
        std::fs::create_dir_all(a.join("sub")).unwrap();
        std::fs::write(a.join("sub").join("f"), [0u8; 100]).unwrap();
        std::fs::write(a.join("g"), [0u8; 23]).unwrap();
        std::fs::create_dir_all(t.path().join("Claude")).unwrap();
        assert_eq!(dir_size(&a), 123);
        assert_eq!(our_folders(t.path()), vec![a]);
    }
}
