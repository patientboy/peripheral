//! Profiles and settings: what Peripheral saves, how it validates what the webview sends, and
//! where each profile's data lives on disk.
//!
//! Saved as `profiles.json` in the app's config folder. A profile's data folder is chosen once,
//! when it is made, and never follows a rename, so the login and history stay where they are.

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

/// The prefix for data folders Peripheral makes under %APPDATA%. Only folders with it are ever
/// offered for reattaching or deleting.
pub const FOLDER_PREFIX: &str = "Peripheral-";
pub const DEFAULT_ID: &str = "default";
pub const ICONS: [&str; 8] = ["spark", "briefcase", "home", "code", "flask", "book", "rocket", "star"];
pub const COLORS: [&str; 6] = ["violet", "teal", "magenta", "olive", "indigo", "sienna"];
pub const STORE_VERSION: u32 = 1;

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Placement {
    pub left: i32,
    pub top: i32,
    pub right: i32,
    pub bottom: i32,
    pub maximized: bool,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(default, rename_all = "camelCase")]
pub struct Profile {
    pub id: String,
    pub name: String,
    pub icon: String,
    pub color: String,
    /// The default profile is Claude Desktop as installed: no separate data folder.
    pub is_default: bool,
    /// Claude Desktop's data (login, history, settings, MCP config): `--user-data-dir`.
    pub data_dir: Option<PathBuf>,
    /// Claude Code's config for this profile: `CLAUDE_CONFIG_DIR`.
    pub config_dir: Option<PathBuf>,
    /// A global shortcut that focuses the profile, or opens it when it isn't running.
    pub hotkey: Option<String>,
    pub launch_at_startup: bool,
    pub restart_on_crash: bool,
    pub remember_window: bool,
    pub window: Option<Placement>,
}

impl Default for Profile {
    fn default() -> Self {
        Profile {
            id: String::new(),
            name: String::new(),
            icon: ICONS[0].into(),
            color: COLORS[0].into(),
            is_default: false,
            data_dir: None,
            config_dir: None,
            hotkey: None,
            launch_at_startup: false,
            restart_on_crash: false,
            remember_window: true,
            window: None,
        }
    }
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(default, rename_all = "camelCase")]
pub struct Settings {
    /// Claude.exe chosen by hand; `None` means find it automatically.
    pub claude_path: Option<PathBuf>,
    pub close_to_tray: bool,
    pub switcher_hotkey: Option<String>,
    /// Warn (never block) when more than this many profiles other than the default run.
    pub resource_threshold: u32,
}

impl Default for Settings {
    fn default() -> Self {
        Settings {
            claude_path: None,
            close_to_tray: true,
            switcher_hotkey: Some("Ctrl+`".into()),
            resource_threshold: 4,
        }
    }
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(default, rename_all = "camelCase")]
pub struct Store {
    pub version: u32,
    pub profiles: Vec<Profile>,
    pub settings: Settings,
}

impl Default for Store {
    fn default() -> Self {
        Store { version: STORE_VERSION, profiles: vec![default_profile()], settings: Settings::default() }
    }
}

pub fn default_profile() -> Profile {
    Profile {
        id: DEFAULT_ID.into(),
        name: "Default".into(),
        icon: "spark".into(),
        color: "olive".into(),
        is_default: true,
        remember_window: false,
        ..Profile::default()
    }
}

/// What the webview sends to make or change a profile.
#[derive(Deserialize, Clone, Debug, Default)]
#[serde(default, rename_all = "camelCase")]
pub struct ProfileInput {
    pub name: String,
    pub icon: String,
    pub color: String,
    pub hotkey: Option<String>,
    pub launch_at_startup: bool,
    pub restart_on_crash: bool,
    pub remember_window: bool,
}

impl Store {
    /// Reads the store, or starts a fresh one. A file that can't be read is kept beside it as
    /// `.bad` so nothing is lost, and the app starts with only the default profile.
    pub fn load(path: &Path) -> Store {
        let Ok(bytes) = std::fs::read(path) else { return Store::default() };
        match serde_json::from_slice::<Store>(&bytes) {
            Ok(mut s) => {
                s.normalise();
                s
            }
            Err(_) => {
                let _ = std::fs::rename(path, path.with_extension("json.bad"));
                Store::default()
            }
        }
    }

    pub fn save(&self, path: &Path) -> std::io::Result<()> {
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir)?;
        }
        let tmp = path.with_extension("json.tmp");
        std::fs::write(&tmp, serde_json::to_vec_pretty(self).expect("store serialises"))?;
        std::fs::rename(tmp, path)
    }

    /// Exactly one default profile, first; everything else valid enough to show.
    pub fn normalise(&mut self) {
        self.version = STORE_VERSION;
        let mut seen_default = false;
        self.profiles.retain(|p| {
            if p.is_default || p.id == DEFAULT_ID {
                let keep = !seen_default;
                seen_default = true;
                keep
            } else {
                !p.id.is_empty() && p.data_dir.is_some()
            }
        });
        if let Some(i) = self.profiles.iter().position(|p| p.is_default || p.id == DEFAULT_ID) {
            let mut d = self.profiles.remove(i);
            d.id = DEFAULT_ID.into();
            d.is_default = true;
            d.data_dir = None;
            d.config_dir = None;
            self.profiles.insert(0, d);
        } else {
            self.profiles.insert(0, default_profile());
        }
        for p in &mut self.profiles {
            if !ICONS.contains(&p.icon.as_str()) {
                p.icon = ICONS[0].into();
            }
            if !COLORS.contains(&p.color.as_str()) {
                p.color = COLORS[0].into();
            }
        }
    }

    pub fn get(&self, id: &str) -> Option<&Profile> {
        self.profiles.iter().find(|p| p.id == id)
    }

    pub fn get_mut(&mut self, id: &str) -> Option<&mut Profile> {
        self.profiles.iter_mut().find(|p| p.id == id)
    }

    /// Is this data folder already some profile's?
    pub fn owns_dir(&self, dir: &Path) -> bool {
        self.profiles.iter().any(|p| p.data_dir.as_deref().is_some_and(|d| same_path(d, dir)))
    }

    /// Hotkeys already taken, by the switcher or another profile.
    pub fn hotkey_taken(&self, hotkey: &str, except_profile: Option<&str>) -> bool {
        let norm = |s: &str| s.to_ascii_lowercase().replace(' ', "");
        let h = norm(hotkey);
        self.settings.switcher_hotkey.as_deref().is_some_and(|s| norm(s) == h)
            || self.profiles.iter().any(|p| Some(p.id.as_str()) != except_profile && p.hotkey.as_deref().is_some_and(|k| norm(k) == h))
    }
}

/// Checks a name: 2 to 30 characters after trimming, no control characters.
pub fn valid_name(name: &str) -> Result<String, String> {
    let n = name.trim();
    let len = n.chars().count();
    if !(2..=30).contains(&len) {
        return Err("A profile name is 2 to 30 characters.".into());
    }
    if n.chars().any(char::is_control) {
        return Err("A profile name can't contain control characters.".into());
    }
    Ok(n.to_string())
}

/// Checks a hotkey's shape. The global shortcut plugin parses it for real when it's registered.
pub fn valid_hotkey(h: &Option<String>) -> Result<Option<String>, String> {
    let Some(h) = h.as_deref().map(str::trim).filter(|h| !h.is_empty()) else { return Ok(None) };
    if h.len() > 40 || !h.chars().all(|c| c.is_ascii_graphic()) {
        return Err("That shortcut isn't valid.".into());
    }
    let parts: Vec<&str> = h.split('+').collect();
    let mods = ["ctrl", "control", "alt", "shift", "super", "cmdorctrl", "commandorcontrol"];
    let has_mod = parts.iter().take(parts.len().saturating_sub(1)).any(|p| mods.contains(&p.to_ascii_lowercase().as_str()));
    if parts.len() < 2 || !has_mod || parts.last().is_some_and(|k| k.is_empty()) {
        return Err("A shortcut needs Ctrl, Alt or Shift and one key, such as Ctrl+Alt+1.".into());
    }
    Ok(Some(h.to_string()))
}

/// Applies validated input to a profile. The default profile keeps its name.
pub fn apply_input(p: &mut Profile, input: &ProfileInput) -> Result<(), String> {
    if !p.is_default {
        p.name = valid_name(&input.name)?;
    }
    if !ICONS.contains(&input.icon.as_str()) {
        return Err("Choose one of the icons.".into());
    }
    if !COLORS.contains(&input.color.as_str()) {
        return Err("Choose one of the colours.".into());
    }
    p.icon = input.icon.clone();
    p.color = input.color.clone();
    p.hotkey = valid_hotkey(&input.hotkey)?;
    p.launch_at_startup = input.launch_at_startup;
    p.restart_on_crash = input.restart_on_crash;
    p.remember_window = input.remember_window;
    Ok(())
}

/// A folder-safe slug: lowercase letters, digits and single dashes; "profile" if nothing is left.
pub fn slug(name: &str) -> String {
    let mut out = String::new();
    for c in name.chars().flat_map(char::to_lowercase) {
        if c.is_ascii_alphanumeric() {
            out.push(c);
        } else if !out.ends_with('-') && !out.is_empty() {
            out.push('-');
        }
    }
    let out = out.trim_end_matches('-').chars().take(24).collect::<String>();
    let out = out.trim_end_matches('-').to_string();
    if out.is_empty() { "profile".into() } else { out }
}

/// A data folder and Claude Code config folder for a new profile, neither of which exists yet.
/// `roaming` is %APPDATA% (Claude's Cowork VM looks for its files under %APPDATA%\<folder>, so the
/// data folder has to sit directly in it); `home` is the user's home folder.
pub fn new_dirs(store: &Store, name: &str, roaming: &Path, home: &Path) -> (PathBuf, PathBuf) {
    let base = slug(name);
    for n in 1.. {
        let s = if n == 1 { base.clone() } else { format!("{base}-{n}") };
        let data = roaming.join(format!("{FOLDER_PREFIX}{s}"));
        let config = home.join(format!(".claude-{s}"));
        if !data.exists() && !config.exists() && !store.owns_dir(&data) {
            return (data, config);
        }
    }
    unreachable!()
}

/// A new profile id: time-based, unique within the store.
pub fn new_id(store: &Store) -> String {
    let t = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_millis()).unwrap_or(0);
    let mut n = 0u32;
    loop {
        let id = format!("p{t:x}{}", if n == 0 { String::new() } else { format!("-{n}") });
        if store.get(&id).is_none() {
            return id;
        }
        n += 1;
    }
}

/// Paths compared the way Windows does: case-insensitive, either slash, no trailing separator.
pub fn same_path(a: &Path, b: &Path) -> bool {
    norm_path(&a.to_string_lossy()) == norm_path(&b.to_string_lossy())
}

pub fn norm_path(s: &str) -> String {
    s.trim().trim_matches('"').replace('/', "\\").trim_end_matches('\\').to_lowercase()
}

/// An exported profile: settings only, never conversations or logins.
#[derive(Serialize, Deserialize, Clone, Debug)]
#[serde(default, rename_all = "camelCase")]
pub struct Export {
    pub app: String,
    pub version: u32,
    pub profiles: Vec<Profile>,
}

impl Default for Export {
    fn default() -> Self {
        Export { app: "Peripheral".into(), version: STORE_VERSION, profiles: Vec::new() }
    }
}

/// Adds imported profiles. Each keeps its data folder only if that folder is Peripheral's kind,
/// sits in %APPDATA%, and no profile has it; otherwise it gets a fresh one. Returns how many.
pub fn import(store: &mut Store, export: Export, roaming: &Path, home: &Path) -> Result<usize, String> {
    if export.app != "Peripheral" {
        return Err("That file isn't a Peripheral export.".into());
    }
    let mut added = 0;
    for mut p in export.profiles.into_iter().filter(|p| !p.is_default && p.id != DEFAULT_ID).take(200) {
        let Ok(name) = valid_name(&p.name) else { continue };
        p.name = name;
        p.id = new_id(store);
        p.hotkey = valid_hotkey(&p.hotkey).ok().flatten().filter(|h| !store.hotkey_taken(h, None));
        let keep = p.data_dir.as_deref().is_some_and(|d| is_our_folder(d, roaming) && !store.owns_dir(d));
        if !keep {
            let (data, config) = new_dirs(store, &p.name, roaming, home);
            p.data_dir = Some(data);
            p.config_dir = Some(config);
        } else if p.config_dir.is_none() {
            p.config_dir = Some(new_dirs(store, &p.name, roaming, home).1);
        }
        p.window = None;
        store.profiles.push(p);
        added += 1;
    }
    store.normalise();
    Ok(added)
}

/// A folder directly in %APPDATA% whose name starts with Peripheral's prefix.
pub fn is_our_folder(dir: &Path, roaming: &Path) -> bool {
    let name_ok = dir
        .file_name()
        .and_then(|n| n.to_str())
        .is_some_and(|n| n.len() > FOLDER_PREFIX.len() && n.starts_with(FOLDER_PREFIX) && !n.contains(['/', '\\']));
    name_ok && dir.parent().is_some_and(|p| same_path(p, roaming))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names() {
        assert!(valid_name("a").is_err());
        assert!(valid_name(&"x".repeat(31)).is_err());
        assert_eq!(valid_name("  Work  ").unwrap(), "Work");
        assert!(valid_name("bad\nname").is_err());
        assert_eq!(valid_name("Zoë").unwrap(), "Zoë");
    }

    #[test]
    fn hotkeys() {
        assert_eq!(valid_hotkey(&None).unwrap(), None);
        assert_eq!(valid_hotkey(&Some("  ".into())).unwrap(), None);
        assert_eq!(valid_hotkey(&Some("Ctrl+Alt+1".into())).unwrap().as_deref(), Some("Ctrl+Alt+1"));
        assert!(valid_hotkey(&Some("A".into())).is_err());
        assert!(valid_hotkey(&Some("Ctrl+".into())).is_err());
        assert!(valid_hotkey(&Some("1+Ctrl".into())).is_err());
    }

    #[test]
    fn slugs() {
        assert_eq!(slug("Work Account"), "work-account");
        assert_eq!(slug("  ¿¿ "), "profile");
        assert_eq!(slug("A/B\\C"), "a-b-c");
        assert!(slug(&"long name ".repeat(10)).len() <= 24);
        assert!(!slug("abc -").ends_with('-'));
    }

    #[test]
    fn fresh_store_has_one_default_first() {
        let mut s = Store { profiles: vec![], ..Store::default() };
        s.normalise();
        assert_eq!(s.profiles.len(), 1);
        assert!(s.profiles[0].is_default);
        let mut p = Profile { id: "x".into(), name: "X".into(), data_dir: Some("C:\\a".into()), ..Profile::default() };
        s.profiles.insert(0, p.clone());
        p.id = "y".into();
        p.icon = "nope".into();
        s.profiles.push(p);
        s.profiles.push(default_profile());
        s.normalise();
        assert_eq!(s.profiles.iter().filter(|p| p.is_default).count(), 1);
        assert!(s.profiles[0].is_default);
        assert_eq!(s.profiles[2].icon, "spark");
    }

    #[test]
    fn dirs_skip_taken_names() {
        let t = tempfile::tempdir().unwrap();
        let roaming = t.path().join("Roaming");
        let home = t.path().join("home");
        std::fs::create_dir_all(roaming.join("Peripheral-work")).unwrap();
        let s = Store::default();
        let (d, c) = new_dirs(&s, "Work", &roaming, &home);
        assert_eq!(d, roaming.join("Peripheral-work-2"));
        assert_eq!(c, home.join(".claude-work-2"));
    }

    #[test]
    fn our_folders_only() {
        let r = Path::new("C:\\Users\\u\\AppData\\Roaming");
        assert!(is_our_folder(&r.join("Peripheral-work"), r));
        assert!(!is_our_folder(&r.join("Peripheral-"), r));
        assert!(!is_our_folder(&r.join("Claude"), r));
        assert!(!is_our_folder(&r.join("x").join("Peripheral-work"), r));
    }

    #[test]
    fn paths_compare_like_windows() {
        assert!(same_path(Path::new("C:/Users/A/"), Path::new("c:\\users\\a")));
        assert!(!same_path(Path::new("C:\\a"), Path::new("C:\\ab")));
    }

    #[test]
    fn hotkey_clash() {
        let mut s = Store::default();
        assert!(s.hotkey_taken("ctrl + `", None));
        s.profiles[0].hotkey = Some("Ctrl+Alt+1".into());
        assert!(s.hotkey_taken("ctrl+alt+1", None));
        assert!(!s.hotkey_taken("ctrl+alt+1", Some(DEFAULT_ID)));
    }

    #[test]
    fn import_reassigns_unsafe_folders() {
        let t = tempfile::tempdir().unwrap();
        let roaming = t.path().join("Roaming");
        let home = t.path().join("home");
        let mut s = Store::default();
        let ex = Export {
            profiles: vec![
                Profile { id: "a".into(), name: "Kept".into(), data_dir: Some(roaming.join("Peripheral-kept")), ..Profile::default() },
                Profile { id: "b".into(), name: "Moved".into(), data_dir: Some("C:\\Windows".into()), ..Profile::default() },
                Profile { id: "c".into(), name: "x".into(), ..Profile::default() },
                default_profile(),
            ],
            ..Export::default()
        };
        assert_eq!(import(&mut s, ex, &roaming, &home).unwrap(), 2);
        assert_eq!(s.profiles.len(), 3);
        assert_eq!(s.profiles[1].data_dir.as_deref(), Some(roaming.join("Peripheral-kept").as_path()));
        assert_eq!(s.profiles[2].data_dir.as_deref(), Some(roaming.join("Peripheral-moved").as_path()));
        assert!(import(&mut s, Export { app: "Other".into(), ..Export::default() }, &roaming, &home).is_err());
    }

    #[test]
    fn bad_file_is_kept_aside() {
        let t = tempfile::tempdir().unwrap();
        let f = t.path().join("profiles.json");
        std::fs::write(&f, b"{not json").unwrap();
        let s = Store::load(&f);
        assert_eq!(s.profiles.len(), 1);
        assert!(t.path().join("profiles.json.bad").exists());
        s.save(&f).unwrap();
        assert_eq!(Store::load(&f), s);
    }
}
