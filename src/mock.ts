// An in-memory stand-in for the Rust side, used only outside Tauri (browser preview). It keeps
// no data between reloads and starts nothing.

import type { Profile, ProfileInput, Settings, Snapshot } from "./api";

const roaming = "C:\\Users\\you\\AppData\\Roaming";

function profile(p: Partial<Profile>): Profile {
  return {
    id: "",
    name: "",
    icon: "spark",
    color: "violet",
    isDefault: false,
    dataDir: null,
    configDir: null,
    hotkey: null,
    launchAtStartup: false,
    restartOnCrash: false,
    rememberWindow: true,
    window: null,
    ...p,
  };
}

const state: Snapshot = {
  profiles: [
    profile({ id: "default", name: "Default", icon: "spark", color: "olive", isDefault: true, rememberWindow: false }),
    profile({ id: "p1", name: "Work", icon: "briefcase", color: "indigo", dataDir: `${roaming}\\Peripheral-work`, configDir: "C:\\Users\\you\\.claude-work", hotkey: "Ctrl+Alt+1", launchAtStartup: true }),
    profile({ id: "p2", name: "Personal", icon: "home", color: "teal", dataDir: `${roaming}\\Peripheral-personal`, configDir: "C:\\Users\\you\\.claude-personal", hotkey: "Ctrl+Alt+2" }),
    profile({ id: "p3", name: "Client research", icon: "flask", color: "magenta", dataDir: `${roaming}\\Peripheral-client-research`, configDir: "C:\\Users\\you\\.claude-client-research" }),
  ],
  settings: { claudePath: null, closeToTray: true, switcherHotkey: "Ctrl+`", resourceThreshold: 4 },
  claude: {
    path: "C:\\Program Files\\WindowsApps\\Claude_1.0.3218.0_x64__pzs8sxrjxfjjc\\app\\Claude.exe",
    kind: "msix",
    version: "1.0.3218.0",
    problem: null,
  },
  live: {
    default: { state: "stopped", processes: 0, hasWindow: false, error: null },
    p1: { state: "running", processes: 7, hasWindow: true, error: null },
    p2: { state: "running", processes: 6, hasWindow: true, error: null },
    p3: { state: "stopped", processes: 0, hasWindow: false, error: null },
  },
  orphans: [],
  running: 2,
  overThreshold: false,
  hotkeyErrors: [],
  roaming,
};

let listener: ((s: Snapshot) => void) | null = null;
let mcp = '{\n  "mcpServers": {\n    "filesystem": {\n      "command": "npx",\n      "args": ["-y", "@modelcontextprotocol/server-filesystem", "C:\\\\Users\\\\you\\\\Documents"]\n    }\n  }\n}\n';

function emit() {
  state.running = state.profiles.filter((p) => !p.isDefault && state.live[p.id]?.state === "running").length;
  state.overThreshold = state.running > state.settings.resourceThreshold;
  listener?.(structuredClone(state));
}

export function mockListen(cb: (s: Snapshot) => void) {
  listener = cb;
}

const sleep = (ms: number) => new Promise((r) => setTimeout(r, ms));

export async function mockCall(cmd: string, a: Record<string, unknown>): Promise<unknown> {
  await sleep(60);
  const id = a.id as string;
  switch (cmd) {
    case "get_state":
      return structuredClone(state);
    case "launch":
      if (state.live[id].state !== "running") {
        state.live[id] = { state: "starting", processes: 0, hasWindow: false, error: null };
        emit();
        setTimeout(() => {
          state.live[id] = { state: "running", processes: 6, hasWindow: true, error: null };
          emit();
        }, 1200);
      }
      return null;
    case "stop":
      state.live[id] = { state: "stopped", processes: 0, hasWindow: false, error: null };
      emit();
      return null;
    case "restart":
      return mockCall("launch", a);
    case "create_profile": {
      const input = a.input as ProfileInput;
      const nid = `p${Date.now()}`;
      state.profiles.push(profile({ ...input, id: nid, dataDir: `${roaming}\\Peripheral-new` }));
      state.live[nid] = { state: "stopped", processes: 0, hasWindow: false, error: null };
      emit();
      return nid;
    }
    case "update_profile": {
      const p = state.profiles.find((p) => p.id === id)!;
      Object.assign(p, a.input as ProfileInput, p.isDefault ? { name: p.name } : {});
      emit();
      return null;
    }
    case "delete_profile":
      state.profiles = state.profiles.filter((p) => p.id !== id);
      emit();
      return null;
    case "move_profile": {
      const i = state.profiles.findIndex((p) => p.id === id);
      const j = Math.min(Math.max(i + (a.by as number), 1), state.profiles.length - 1);
      const [p] = state.profiles.splice(i, 1);
      state.profiles.splice(j, 0, p);
      emit();
      return null;
    }
    case "disk_usage":
      return { default: 412_000_000, p1: 1_830_000_000, p2: 655_000_000, p3: 98_000_000 };
    case "get_mcp":
      return mcp;
    case "set_mcp":
      JSON.parse(a.text as string);
      mcp = a.text as string;
      return null;
    case "list_unlinked":
      return [{ path: `${roaming}\\Peripheral-old-test`, name: "old-test", size: 240_000_000 }];
    case "set_settings":
      state.settings = a.settings as Settings;
      emit();
      return null;
    case "redetect":
      return state.claude;
    case "get_autostart":
      return false;
    default:
      return null;
  }
}
