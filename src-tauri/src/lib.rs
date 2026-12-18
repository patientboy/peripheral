//! Peripheral: run several Claude Desktop logins side by side.
//!
//! The Rust side owns everything that touches the system: the saved profiles, finding and
//! starting Claude, watching which instances run, their windows, the tray and global shortcuts.
//! The webview only asks, through the commands below, each of which checks what it's given.

mod claude;
mod profiles;
mod system;
mod winctl;

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::{Duration, Instant};

use serde::Serialize;
use tauri::menu::{Menu, MenuItem, PredefinedMenuItem};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::{AppHandle, Emitter, Manager, State, WebviewUrl, WebviewWindowBuilder, WindowEvent};
use tauri_plugin_autostart::ManagerExt as _;
use tauri_plugin_global_shortcut::{GlobalShortcutExt, Shortcut, ShortcutState};
use tauri_plugin_opener::OpenerExt;

use claude::{Detected, Instance, Scanner};
use profiles::{Export, Profile, ProfileInput, Settings, Store, DEFAULT_ID};

const BACKGROUND_ARG: &str = "--background";
const TRAY: &str = "peripheral";
const POLL: Duration = Duration::from_millis(1500);
/// How long a launched profile shows "Starting" before Peripheral says it didn't start.
const START_GRACE: Duration = Duration::from_secs(25);

struct Core {
    store_path: PathBuf,
    roaming: PathBuf,
    home: PathBuf,
    log_path: Option<PathBuf>,
    store: Mutex<Store>,
    detected: Mutex<Detected>,
    scanner: Mutex<Scanner>,
    live: Mutex<Live>,
    hotkeys: Mutex<Hotkeys>,
}

#[derive(Default)]
struct Live {
    instances: Vec<Instance>,
    /// Profiles Peripheral launched that haven't shown a process yet.
    starting: HashMap<String, Instant>,
    /// Profiles Peripheral is stopping: their exit isn't a crash.
    stopping: HashSet<String>,
    /// Profiles whose window has been put back where it was during this run.
    placed: HashSet<String>,
    /// Recent automatic restarts per profile, to give up on one that keeps closing.
    restarts: HashMap<String, Vec<Instant>>,
    running_before: HashSet<String>,
    /// Profiles whose last launch failed, and why.
    failed: HashMap<String, String>,
    last_sent: Option<String>,
}

#[derive(Default)]
struct Hotkeys {
    /// Shortcut id to profile id; the switcher's shortcut maps to "".
    actions: HashMap<u32, String>,
    errors: Vec<String>,
}

#[derive(Serialize, Clone, PartialEq)]
#[serde(rename_all = "camelCase")]
struct LiveStatus {
    /// "running", "starting", "stopped" or "failed".
    state: String,
    processes: usize,
    has_window: bool,
    error: Option<String>,
}

#[derive(Serialize, Clone, PartialEq)]
#[serde(rename_all = "camelCase")]
struct Snapshot {
    profiles: Vec<Profile>,
    settings: Settings,
    claude: Detected,
    live: HashMap<String, LiveStatus>,
    /// Running Claude instances with a data folder no profile has.
    orphans: Vec<String>,
    running: usize,
    over_threshold: bool,
    hotkey_errors: Vec<String>,
    roaming: String,
}

fn core(app: &AppHandle) -> State<'_, Core> {
    app.state::<Core>()
}

impl Core {
    fn save(&self, store: &Store) -> Result<(), String> {
        store.save(&self.store_path).map_err(|e| format!("Couldn't save profiles: {e}"))
    }

    fn log(&self, line: &str) {
        let Some(p) = &self.log_path else { return };
        if let Some(d) = p.parent() {
            let _ = std::fs::create_dir_all(d);
        }
        let t = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0);
        use std::io::Write;
        if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(p) {
            let _ = writeln!(f, "{t} {line}");
        }
    }

    /// The instance a profile is running as, if any.
    fn instance_of<'a>(p: &Profile, instances: &'a [Instance]) -> Option<&'a Instance> {
        let want = p.data_dir.as_deref().map(|d| profiles::norm_path(&d.to_string_lossy()));
        instances.iter().find(|i| i.data_dir == want)
    }

    fn snapshot(&self) -> Snapshot {
        let store = self.store.lock().unwrap().clone();
        let live = self.live.lock().unwrap();
        let mut map = HashMap::new();
        let mut running = 0;
        for p in &store.profiles {
            let inst = Core::instance_of(p, &live.instances);
            let state = if inst.is_some() {
                if !p.is_default {
                    running += 1;
                }
                "running"
            } else if live.starting.contains_key(&p.id) {
                "starting"
            } else if live.failed.contains_key(&p.id) {
                "failed"
            } else {
                "stopped"
            };
            map.insert(
                p.id.clone(),
                LiveStatus {
                    state: state.into(),
                    processes: inst.map_or(0, |i| i.pids.len()),
                    has_window: inst.is_some_and(|i| i.main.is_some() && winctl::main_window(&i.pids).is_some()),
                    error: live.failed.get(&p.id).cloned(),
                },
            );
        }
        let orphans = live
            .instances
            .iter()
            .filter(|i| i.data_dir.is_some() && !store.profiles.iter().any(|p| Core::instance_of(p, std::slice::from_ref(i)).is_some()))
            .filter_map(|i| i.raw_dir.clone())
            .collect();
        Snapshot {
            over_threshold: running > store.settings.resource_threshold as usize,
            running,
            orphans,
            live: map,
            claude: self.detected.lock().unwrap().clone(),
            hotkey_errors: self.hotkeys.lock().unwrap().errors.clone(),
            roaming: self.roaming.to_string_lossy().to_string(),
            profiles: store.profiles,
            settings: store.settings,
        }
    }

    fn claude_exe(&self) -> Result<PathBuf, String> {
        let d = self.detected.lock().unwrap().clone();
        d.path.ok_or_else(|| d.problem.unwrap_or_else(|| "Claude Desktop wasn't found.".into()))
    }

    fn profile(&self, id: &str) -> Result<Profile, String> {
        self.store.lock().unwrap().get(id).cloned().ok_or_else(|| "That profile doesn't exist any more.".to_string())
    }
}

/// Rescans processes, keeps windows titled and placed, restarts what crashed, and tells the
/// webview and tray when anything they show changed.
fn tick(app: &AppHandle) {
    let c = core(app);
    let known = c.detected.lock().unwrap().path.clone();
    let instances = c.scanner.lock().unwrap().scan(known.as_deref());
    let store = c.store.lock().unwrap().clone();
    let mut to_restart = Vec::new();
    let mut placements = Vec::new();
    {
        let mut live = c.live.lock().unwrap();
        let mut running_now = HashSet::new();
        for p in &store.profiles {
            let Some(inst) = Core::instance_of(p, &instances) else { continue };
            running_now.insert(p.id.clone());
            live.starting.remove(&p.id);
            live.failed.remove(&p.id);
            let Some(h) = winctl::main_window(&inst.pids) else { continue };
            if !p.is_default {
                winctl::retitle(h, &format!("Claude - {}", p.name));
            }
            if p.remember_window {
                if !live.placed.contains(&p.id) {
                    if let Some(w) = &p.window {
                        winctl::set_placement(h, w);
                    }
                    live.placed.insert(p.id.clone());
                } else if let Some(now) = winctl::placement(h) {
                    if p.window.as_ref() != Some(&now) {
                        placements.push((p.id.clone(), now));
                    }
                }
            }
        }
        let now = Instant::now();
        live.starting.retain(|_, t| now.duration_since(*t) < START_GRACE);
        for id in live.running_before.clone() {
            if running_now.contains(&id) {
                continue;
            }
            live.placed.remove(&id);
            let deliberate = live.stopping.remove(&id);
            let Some(p) = store.get(&id) else { continue };
            if deliberate || !p.restart_on_crash {
                continue;
            }
            let recent = live.restarts.entry(id.clone()).or_default();
            recent.retain(|t| now.duration_since(*t) < Duration::from_secs(600));
            if recent.len() < 3 {
                recent.push(now);
                to_restart.push(p.clone());
            } else {
                live.failed.insert(id.clone(), "It closed 3 times in 10 minutes, so Peripheral stopped reopening it.".into());
            }
        }
        // A profile being stopped that is already gone needs no more waiting.
        live.stopping.retain(|id| running_now.contains(id));
        live.running_before = running_now;
        live.instances = instances;
    }
    if !placements.is_empty() {
        let mut s = c.store.lock().unwrap();
        for (id, w) in placements {
            if let Some(p) = s.get_mut(&id) {
                p.window = Some(w);
            }
        }
        let _ = c.save(&s);
    }
    for p in to_restart {
        c.log(&format!("reopening {} after it closed", p.id));
        let _ = launch_profile(app, &p);
    }
    publish(app, false);
}

/// Sends the snapshot to every window and refreshes the tray, if anything changed (or `force`).
fn publish(app: &AppHandle, force: bool) {
    let c = core(app);
    let snap = c.snapshot();
    let json = serde_json::to_string(&snap).unwrap_or_default();
    {
        let mut live = c.live.lock().unwrap();
        if !force && live.last_sent.as_deref() == Some(json.as_str()) {
            return;
        }
        live.last_sent = Some(json);
    }
    let _ = app.emit("state", &snap);
    refresh_tray(app, &snap);
}

fn launch_profile(app: &AppHandle, p: &Profile) -> Result<(), String> {
    let c = core(app);
    let exe = c.claude_exe()?;
    let result = claude::launch(&exe, p.data_dir.as_deref(), p.config_dir.as_deref());
    let mut live = c.live.lock().unwrap();
    match &result {
        Ok(()) => {
            live.failed.remove(&p.id);
            live.starting.insert(p.id.clone(), Instant::now());
        }
        Err(e) => {
            live.failed.insert(p.id.clone(), e.clone());
        }
    }
    drop(live);
    c.log(&format!("launch {}: {}", p.id, result.as_ref().map_or_else(|e| e.as_str(), |_| "ok")));
    result
}

/// Focuses a running profile's window, or opens the profile.
fn activate(app: &AppHandle, id: &str) -> Result<(), String> {
    let c = core(app);
    let p = c.profile(id)?;
    let inst = Core::instance_of(&p, &c.live.lock().unwrap().instances).cloned();
    if let Some(inst) = inst {
        if let Some(h) = winctl::main_window(&inst.pids) {
            winctl::focus(h);
        }
        // Running without a window (closed to Claude's tray): starting it again asks the
        // running copy to show itself.
        else {
            launch_profile(app, &p)?;
        }
        return Ok(());
    }
    launch_profile(app, &p)?;
    publish(app, false);
    Ok(())
}

fn stop_profile(app: &AppHandle, id: &str) -> Result<bool, String> {
    let c = core(app);
    let p = c.profile(id)?;
    let inst = Core::instance_of(&p, &c.live.lock().unwrap().instances).cloned();
    let Some(inst) = inst else { return Ok(false) };
    c.live.lock().unwrap().stopping.insert(p.id.clone());
    c.scanner.lock().unwrap().kill(&inst.pids);
    c.log(&format!("stop {}", p.id));
    Ok(true)
}

// ───────── Commands ─────────

#[tauri::command]
fn get_state(app: AppHandle) -> Snapshot {
    core(&app).snapshot()
}

#[tauri::command]
fn launch(app: AppHandle, id: String) -> Result<(), String> {
    activate(&app, &id)
}

#[tauri::command]
fn stop(app: AppHandle, id: String) -> Result<(), String> {
    stop_profile(&app, &id)?;
    tick(&app);
    Ok(())
}

#[tauri::command]
async fn restart(app: AppHandle, id: String) -> Result<(), String> {
    let was = stop_profile(&app, &id)?;
    if was {
        // Wait up to 8 s for it to go, so the new copy doesn't just hand over to the old one.
        for _ in 0..32 {
            tokio_sleep(Duration::from_millis(250)).await;
            tick(&app);
            let c = core(&app);
            let p = c.profile(&id)?;
            if Core::instance_of(&p, &c.live.lock().unwrap().instances).is_none() {
                break;
            }
        }
    }
    let p = core(&app).profile(&id)?;
    launch_profile(&app, &p)?;
    publish(&app, false);
    Ok(())
}

async fn tokio_sleep(d: Duration) {
    let _ = tauri::async_runtime::spawn_blocking(move || std::thread::sleep(d)).await;
}

#[tauri::command]
fn create_profile(app: AppHandle, input: ProfileInput, copy_tools_from: Option<String>) -> Result<String, String> {
    let c = core(&app);
    let mut store = c.store.lock().unwrap();
    let mut p = Profile { id: profiles::new_id(&store), ..Profile::default() };
    profiles::apply_input(&mut p, &input)?;
    if let Some(h) = &p.hotkey {
        if store.hotkey_taken(h, None) {
            return Err(format!("{h} is already used by another shortcut."));
        }
    }
    let (data, config) = profiles::new_dirs(&store, &p.name, &c.roaming, &c.home);
    std::fs::create_dir_all(&data).map_err(|e| format!("Couldn't make the profile's data folder: {e}"))?;
    p.data_dir = Some(data.clone());
    p.config_dir = Some(config);
    if let Some(src) = copy_tools_from.filter(|s| !s.is_empty()) {
        let src = store.get(&src).cloned().ok_or("The profile to copy from doesn't exist any more.")?;
        system::copy_mcp(&mcp_path(&src, &c.roaming), &data.join(system::MCP_FILE))?;
    }
    let id = p.id.clone();
    store.profiles.push(p);
    c.save(&store)?;
    drop(store);
    register_hotkeys(&app);
    publish(&app, true);
    Ok(id)
}

#[tauri::command]
fn update_profile(app: AppHandle, id: String, input: ProfileInput) -> Result<(), String> {
    let c = core(&app);
    let mut store = c.store.lock().unwrap();
    let mut p = store.get(&id).cloned().ok_or("That profile doesn't exist any more.")?;
    profiles::apply_input(&mut p, &input)?;
    if let Some(h) = &p.hotkey {
        if store.hotkey_taken(h, Some(&id)) {
            return Err(format!("{h} is already used by another shortcut."));
        }
    }
    *store.get_mut(&id).unwrap() = p;
    c.save(&store)?;
    drop(store);
    register_hotkeys(&app);
    publish(&app, true);
    Ok(())
}

/// Removes a profile from Peripheral. Its data folder stays, and can be reattached later.
#[tauri::command]
fn delete_profile(app: AppHandle, id: String) -> Result<(), String> {
    let c = core(&app);
    if id == DEFAULT_ID {
        return Err("The default profile can't be deleted.".into());
    }
    let p = c.profile(&id)?;
    if Core::instance_of(&p, &c.live.lock().unwrap().instances).is_some() {
        return Err("Stop this profile before deleting it.".into());
    }
    let mut store = c.store.lock().unwrap();
    store.profiles.retain(|p| p.id != id);
    c.save(&store)?;
    drop(store);
    register_hotkeys(&app);
    publish(&app, true);
    Ok(())
}

/// Moves a profile up or down the list.
#[tauri::command]
fn move_profile(app: AppHandle, id: String, by: i32) -> Result<(), String> {
    let c = core(&app);
    let mut store = c.store.lock().unwrap();
    let i = store.profiles.iter().position(|p| p.id == id).ok_or("That profile doesn't exist any more.")?;
    let j = (i as i64 + by.clamp(-1, 1) as i64).clamp(1, store.profiles.len() as i64 - 1) as usize;
    if i == 0 || i == j {
        return Ok(());
    }
    let p = store.profiles.remove(i);
    store.profiles.insert(j, p);
    c.save(&store)?;
    drop(store);
    publish(&app, true);
    Ok(())
}

#[tauri::command]
fn open_data_folder(app: AppHandle, id: String) -> Result<(), String> {
    let c = core(&app);
    let p = c.profile(&id)?;
    let dir = match &p.data_dir {
        Some(d) => d.clone(),
        None => system::default_data_dir(&c.roaming),
    };
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    app.opener().open_path(dir.to_string_lossy(), None::<&str>).map_err(|e| e.to_string())
}

#[tauri::command]
fn open_terminal(app: AppHandle, id: String) -> Result<(), String> {
    let c = core(&app);
    let p = c.profile(&id)?;
    system::open_terminal(&p.name, p.config_dir.as_deref(), &c.home)
}

fn mcp_path(p: &Profile, roaming: &Path) -> PathBuf {
    p.data_dir.clone().unwrap_or_else(|| system::default_data_dir(roaming)).join(system::MCP_FILE)
}

#[tauri::command]
fn get_mcp(app: AppHandle, id: String) -> Result<String, String> {
    let c = core(&app);
    let p = c.profile(&id)?;
    system::read_mcp(&mcp_path(&p, &c.roaming))
}

#[tauri::command]
fn set_mcp(app: AppHandle, id: String, text: String) -> Result<(), String> {
    let c = core(&app);
    let p = c.profile(&id)?;
    system::write_mcp(&mcp_path(&p, &c.roaming), &text)
}

#[tauri::command]
async fn disk_usage(app: AppHandle) -> Result<HashMap<String, u64>, String> {
    let c = core(&app);
    let roaming = c.roaming.clone();
    let dirs: Vec<(String, Vec<PathBuf>)> = c
        .store
        .lock()
        .unwrap()
        .profiles
        .iter()
        .map(|p| {
            let mut v = vec![p.data_dir.clone().unwrap_or_else(|| system::default_data_dir(&roaming))];
            v.extend(p.config_dir.clone());
            (p.id.clone(), v)
        })
        .collect();
    tauri::async_runtime::spawn_blocking(move || dirs.into_iter().map(|(id, ds)| (id, ds.iter().map(|d| system::dir_size(d)).sum())).collect())
        .await
        .map_err(|e| e.to_string())
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct Unlinked {
    path: String,
    name: String,
    size: u64,
}

fn unlinked_dirs(c: &Core) -> Vec<PathBuf> {
    let store = c.store.lock().unwrap();
    system::our_folders(&c.roaming).into_iter().filter(|d| !store.owns_dir(d)).collect()
}

#[tauri::command]
async fn list_unlinked(app: AppHandle) -> Vec<Unlinked> {
    let dirs = unlinked_dirs(&core(&app));
    tauri::async_runtime::spawn_blocking(move || {
        dirs.into_iter()
            .map(|d| Unlinked {
                name: d.file_name().map(|n| n.to_string_lossy().trim_start_matches(profiles::FOLDER_PREFIX).to_string()).unwrap_or_default(),
                size: system::dir_size(&d),
                path: d.to_string_lossy().to_string(),
            })
            .collect()
    })
    .await
    .unwrap_or_default()
}

/// Makes a profile for an existing data folder: an unlinked one Peripheral made, or the folder of
/// a Claude instance that is running without a profile.
#[tauri::command]
fn reattach(app: AppHandle, path: String, name: String) -> Result<String, String> {
    let c = core(&app);
    let dir = PathBuf::from(&path);
    let unlinked = unlinked_dirs(&c).iter().any(|d| profiles::same_path(d, &dir));
    let orphan = c.snapshot().orphans.iter().any(|o| profiles::same_path(Path::new(o), &dir));
    if !unlinked && !orphan {
        return Err("That folder can't be attached.".into());
    }
    let name = profiles::valid_name(&name)?;
    let mut store = c.store.lock().unwrap();
    let config = profiles::new_dirs(&store, &name, &c.roaming, &c.home).1;
    let p = Profile { id: profiles::new_id(&store), name, data_dir: Some(dir), config_dir: Some(config), ..Profile::default() };
    let id = p.id.clone();
    store.profiles.push(p);
    c.save(&store)?;
    drop(store);
    publish(&app, true);
    Ok(id)
}

/// Deletes an unlinked data folder for good: its login, history and settings.
#[tauri::command]
fn delete_unlinked(app: AppHandle, path: String) -> Result<(), String> {
    let c = core(&app);
    let dir = unlinked_dirs(&c).into_iter().find(|d| profiles::same_path(d, Path::new(&path))).ok_or("That folder can't be deleted from here.")?;
    let running = c.live.lock().unwrap().instances.iter().any(|i| i.data_dir.as_deref() == Some(profiles::norm_path(&path).as_str()));
    if running {
        return Err("Claude is still running from that folder.".into());
    }
    std::fs::remove_dir_all(&dir).map_err(|e| format!("Couldn't delete it: {e}"))?;
    c.log(&format!("deleted unlinked folder {}", dir.display()));
    Ok(())
}

#[tauri::command]
fn set_settings(app: AppHandle, settings: Settings) -> Result<(), String> {
    let c = core(&app);
    let switcher = profiles::valid_hotkey(&settings.switcher_hotkey)?;
    let mut store = c.store.lock().unwrap();
    if let Some(h) = &switcher {
        let clash = store.profiles.iter().any(|p| p.hotkey.as_deref().is_some_and(|k| k.eq_ignore_ascii_case(h)));
        if clash {
            return Err(format!("{h} is already a profile's shortcut."));
        }
    }
    let path_changed = store.settings.claude_path != settings.claude_path;
    if let Some(p) = &settings.claude_path {
        if !p.is_file() || !p.file_name().and_then(|n| n.to_str()).is_some_and(|n| n.eq_ignore_ascii_case("claude.exe")) {
            return Err("Choose Claude.exe.".into());
        }
    }
    store.settings = Settings {
        claude_path: settings.claude_path,
        close_to_tray: settings.close_to_tray,
        switcher_hotkey: switcher,
        resource_threshold: settings.resource_threshold.clamp(1, 50),
    };
    c.save(&store)?;
    let manual = store.settings.claude_path.clone();
    drop(store);
    if path_changed {
        *c.detected.lock().unwrap() = claude::detect(manual.as_deref());
    }
    register_hotkeys(&app);
    publish(&app, true);
    Ok(())
}

#[tauri::command]
async fn redetect(app: AppHandle) -> Detected {
    let manual = core(&app).store.lock().unwrap().settings.claude_path.clone();
    let d = tauri::async_runtime::spawn_blocking(move || claude::detect(manual.as_deref())).await.unwrap_or_default();
    let c = core(&app);
    c.log(&format!("detect: {:?} {:?} {:?}", d.kind, d.version, d.path));
    *c.detected.lock().unwrap() = d.clone();
    publish(&app, true);
    d
}

#[tauri::command]
fn get_autostart(app: AppHandle) -> bool {
    app.autolaunch().is_enabled().unwrap_or(false)
}

#[tauri::command]
fn set_autostart(app: AppHandle, on: bool) -> Result<(), String> {
    let r = if on { app.autolaunch().enable() } else { app.autolaunch().disable() };
    r.map_err(|e| e.to_string())
}

#[tauri::command]
fn export_profiles(app: AppHandle, path: String) -> Result<usize, String> {
    let path = PathBuf::from(path);
    if path.extension().and_then(|e| e.to_str()).map(str::to_ascii_lowercase).as_deref() != Some("json") {
        return Err("Save the export as a .json file.".into());
    }
    let c = core(&app);
    let profiles: Vec<Profile> = c.store.lock().unwrap().profiles.iter().filter(|p| !p.is_default).cloned().map(|p| Profile { window: None, ..p }).collect();
    let n = profiles.len();
    let json = serde_json::to_vec_pretty(&Export { profiles, ..Export::default() }).map_err(|e| e.to_string())?;
    std::fs::write(&path, json).map_err(|e| format!("Couldn't save the export: {e}"))?;
    Ok(n)
}

#[tauri::command]
fn import_profiles(app: AppHandle, path: String) -> Result<usize, String> {
    let meta = std::fs::metadata(&path).map_err(|e| format!("Couldn't read that file: {e}"))?;
    if meta.len() > 5_000_000 {
        return Err("That file is too big to be a Peripheral export.".into());
    }
    let bytes = std::fs::read(&path).map_err(|e| format!("Couldn't read that file: {e}"))?;
    let export: Export = serde_json::from_slice(&bytes).map_err(|_| "That file isn't a Peripheral export.".to_string())?;
    let c = core(&app);
    let mut store = c.store.lock().unwrap();
    let n = profiles::import(&mut store, export, &c.roaming, &c.home)?;
    c.save(&store)?;
    drop(store);
    register_hotkeys(&app);
    publish(&app, true);
    Ok(n)
}

#[tauri::command]
fn show_switcher(app: AppHandle) {
    toggle_switcher(&app, Some(true));
}

#[tauri::command]
fn hide_switcher(app: AppHandle) {
    toggle_switcher(&app, Some(false));
}

#[tauri::command]
fn show_main(app: AppHandle) {
    show_main_window(&app);
}

#[tauri::command]
fn quit(app: AppHandle) {
    app.exit(0);
}

// ───────── Windows, tray and shortcuts ─────────

fn show_main_window(app: &AppHandle) {
    if let Some(w) = app.get_webview_window("main") {
        let _ = w.show();
        let _ = w.unminimize();
        let _ = w.set_focus();
    }
}

fn toggle_switcher(app: &AppHandle, show: Option<bool>) {
    let Some(w) = app.get_webview_window("switcher") else { return };
    let visible = w.is_visible().unwrap_or(false);
    if show.unwrap_or(!visible) {
        let _ = w.center();
        let _ = w.show();
        let _ = w.set_focus();
        let _ = app.emit_to("switcher", "switcher-open", ());
    } else {
        let _ = w.hide();
    }
}

fn register_hotkeys(app: &AppHandle) {
    let gs = app.global_shortcut();
    let _ = gs.unregister_all();
    let store = core(app).store.lock().unwrap().clone();
    let mut wanted: Vec<(String, String)> = Vec::new();
    if let Some(h) = &store.settings.switcher_hotkey {
        wanted.push((h.clone(), String::new()));
    }
    for p in &store.profiles {
        if let Some(h) = &p.hotkey {
            wanted.push((h.clone(), p.id.clone()));
        }
    }
    let mut hk = Hotkeys::default();
    for (text, action) in wanted {
        let Ok(sc) = text.parse::<Shortcut>() else {
            hk.errors.push(format!("{text} isn't a shortcut Peripheral understands."));
            continue;
        };
        if gs.register(sc).is_err() {
            hk.errors.push(format!("{text} is taken by another app."));
            continue;
        }
        hk.actions.insert(sc.id(), action);
    }
    *core(app).hotkeys.lock().unwrap() = hk;
}

fn on_shortcut(app: &AppHandle, sc: &Shortcut) {
    let action = core(app).hotkeys.lock().unwrap().actions.get(&sc.id()).cloned();
    match action.as_deref() {
        Some("") => toggle_switcher(app, None),
        Some(id) => {
            let _ = activate(app, id);
        }
        None => {}
    }
}

fn refresh_tray(app: &AppHandle, snap: &Snapshot) {
    let Some(tray) = app.tray_by_id(TRAY) else { return };
    let mut tip = match snap.running {
        0 => "Peripheral: no profiles running".to_string(),
        1 => "Peripheral: 1 profile running".to_string(),
        n => format!("Peripheral: {n} profiles running"),
    };
    if snap.over_threshold {
        tip.push_str(&format!(" (more than {})", snap.settings.resource_threshold));
    }
    let _ = tray.set_tooltip(Some(tip));
    if let Ok(menu) = tray_menu(app, snap) {
        let _ = tray.set_menu(Some(menu));
    }
}

fn tray_menu(app: &AppHandle, snap: &Snapshot) -> tauri::Result<Menu<tauri::Wry>> {
    let menu = Menu::new(app)?;
    for p in &snap.profiles {
        let running = snap.live.get(&p.id).is_some_and(|l| l.state == "running");
        let label = if running { format!("{}  (running)", p.name) } else { p.name.clone() };
        menu.append(&MenuItem::with_id(app, format!("p:{}", p.id), label, true, None::<&str>)?)?;
    }
    menu.append(&PredefinedMenuItem::separator(app)?)?;
    menu.append(&MenuItem::with_id(app, "switcher", "Switch profile…", true, None::<&str>)?)?;
    menu.append(&MenuItem::with_id(app, "show", "Open Peripheral", true, None::<&str>)?)?;
    menu.append(&PredefinedMenuItem::separator(app)?)?;
    menu.append(&MenuItem::with_id(app, "quit", "Quit Peripheral", true, None::<&str>)?)?;
    Ok(menu)
}

fn build_tray(app: &AppHandle) -> tauri::Result<()> {
    let snap = core(app).snapshot();
    let mut b = TrayIconBuilder::with_id(TRAY)
        .tooltip("Peripheral")
        .menu(&tray_menu(app, &snap)?)
        .show_menu_on_left_click(false)
        .on_menu_event(|app, e| match e.id().as_ref() {
            "show" => show_main_window(app),
            "switcher" => toggle_switcher(app, Some(true)),
            "quit" => app.exit(0),
            id => {
                if let Some(pid) = id.strip_prefix("p:") {
                    let _ = activate(app, pid);
                }
            }
        })
        .on_tray_icon_event(|tray, e| {
            if let TrayIconEvent::Click { button: MouseButton::Left, button_state: MouseButtonState::Up, .. } = e {
                show_main_window(tray.app_handle());
            }
        });
    if let Some(icon) = app.default_window_icon() {
        b = b.icon(icon.clone());
    }
    b.build(app)?;
    Ok(())
}

pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_single_instance::init(|app, _args, _cwd| show_main_window(app)))
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_autostart::init(tauri_plugin_autostart::MacosLauncher::LaunchAgent, Some(vec![BACKGROUND_ARG])))
        .plugin(
            tauri_plugin_global_shortcut::Builder::new()
                .with_handler(|app, sc, e| {
                    if e.state() == ShortcutState::Pressed {
                        on_shortcut(app, sc);
                    }
                })
                .build(),
        )
        .setup(|app| {
            let handle = app.handle().clone();
            let config = app.path().app_config_dir()?;
            let roaming = system::roaming_dir().or_else(|| app.path().data_dir().ok()).ok_or("no app data folder")?;
            let home = app.path().home_dir()?;
            let store_path = config.join("profiles.json");
            let store = Store::load(&store_path);
            let detected = claude::detect(store.settings.claude_path.as_deref());
            let c = Core {
                store_path,
                roaming,
                home,
                log_path: app.path().app_log_dir().ok().map(|d| d.join("diagnostics.log")),
                store: Mutex::new(store),
                detected: Mutex::new(detected.clone()),
                scanner: Mutex::new(Scanner::new()),
                live: Mutex::new(Live::default()),
                hotkeys: Mutex::new(Hotkeys::default()),
            };
            c.log(&format!("start {}: claude {:?} {:?} {:?}", env!("CARGO_PKG_VERSION"), detected.kind, detected.version, detected.path));
            app.manage(c);

            WebviewWindowBuilder::new(app, "switcher", WebviewUrl::App("index.html?view=switcher".into()))
                .title("Switch profile")
                .inner_size(520.0, 420.0)
                .resizable(false)
                .decorations(false)
                .always_on_top(true)
                .skip_taskbar(true)
                .visible(false)
                .center()
                .build()?;

            build_tray(&handle)?;
            register_hotkeys(&handle);
            tick(&handle);

            // Profiles set to open with Peripheral, unless they already run.
            let store = core(&handle).store.lock().unwrap().clone();
            let live = core(&handle).live.lock().unwrap().instances.clone();
            for p in store.profiles.iter().filter(|p| p.launch_at_startup) {
                if Core::instance_of(p, &live).is_none() {
                    let _ = launch_profile(&handle, p);
                }
            }

            if !std::env::args().any(|a| a == BACKGROUND_ARG) {
                show_main_window(&handle);
            }

            let h = handle.clone();
            std::thread::spawn(move || loop {
                std::thread::sleep(POLL);
                tick(&h);
            });
            Ok(())
        })
        .on_window_event(|w, e| {
            if let WindowEvent::CloseRequested { api, .. } = e {
                if w.label() == "main" && core(w.app_handle()).store.lock().unwrap().settings.close_to_tray {
                    api.prevent_close();
                    let _ = w.hide();
                }
                if w.label() == "switcher" {
                    api.prevent_close();
                    let _ = w.hide();
                }
            }
        })
        .invoke_handler(tauri::generate_handler![
            get_state,
            launch,
            stop,
            restart,
            create_profile,
            update_profile,
            delete_profile,
            move_profile,
            open_data_folder,
            open_terminal,
            get_mcp,
            set_mcp,
            disk_usage,
            list_unlinked,
            reattach,
            delete_unlinked,
            set_settings,
            redetect,
            get_autostart,
            set_autostart,
            export_profiles,
            import_profiles,
            show_switcher,
            hide_switcher,
            show_main,
            quit
        ])
        .run(tauri::generate_context!())
        .expect("error while running Peripheral");
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_shortcuts_parse() {
        assert!("Ctrl+`".parse::<Shortcut>().is_ok());
        assert!("Ctrl+Alt+1".parse::<Shortcut>().is_ok());
        for s in ["Ctrl+Alt+Up", "Ctrl+Shift+F5", "Ctrl+Alt+A", "Ctrl+Alt+Space", "Ctrl+Super+Enter"] {
            assert!(s.parse::<Shortcut>().is_ok(), "{s}");
        }
        assert!("Ctrl+Shift+Space".parse::<Shortcut>().is_ok());
    }
}
