// The commands the Rust side offers, typed. In a plain browser (the preview, `npm run dev`
// without Tauri) a small in-memory stand-in answers instead, so the interface can be looked at.

export type Placement = { left: number; top: number; right: number; bottom: number; maximized: boolean };

export type Profile = {
  id: string;
  name: string;
  icon: string;
  color: string;
  isDefault: boolean;
  dataDir: string | null;
  configDir: string | null;
  hotkey: string | null;
  launchAtStartup: boolean;
  restartOnCrash: boolean;
  rememberWindow: boolean;
  window: Placement | null;
};

export type Settings = {
  claudePath: string | null;
  closeToTray: boolean;
  switcherHotkey: string | null;
  resourceThreshold: number;
};

export type Detected = { path: string | null; kind: string | null; version: string | null; problem: string | null };

export type LiveStatus = { state: "running" | "starting" | "stopped" | "failed"; processes: number; hasWindow: boolean; error: string | null };

export type Snapshot = {
  profiles: Profile[];
  settings: Settings;
  claude: Detected;
  live: Record<string, LiveStatus>;
  orphans: string[];
  running: number;
  overThreshold: boolean;
  hotkeyErrors: string[];
  roaming: string;
};

export type ProfileInput = {
  name: string;
  icon: string;
  color: string;
  hotkey: string | null;
  launchAtStartup: boolean;
  restartOnCrash: boolean;
  rememberWindow: boolean;
};

export type Unlinked = { path: string; name: string; size: number };

export const inTauri = "__TAURI_INTERNALS__" in window;

type Listener = (s: Snapshot) => void;

export async function call<T>(cmd: string, args: Record<string, unknown> = {}): Promise<T> {
  if (inTauri) {
    const { invoke } = await import("@tauri-apps/api/core");
    return invoke<T>(cmd, args);
  }
  return (await import("./mock")).mockCall(cmd, args) as Promise<T>;
}

export async function onState(cb: Listener): Promise<void> {
  if (inTauri) {
    const { listen } = await import("@tauri-apps/api/event");
    await listen<Snapshot>("state", (e) => cb(e.payload));
  } else {
    (await import("./mock")).mockListen(cb);
  }
}

export async function onEvent(name: string, cb: () => void): Promise<void> {
  if (!inTauri) return;
  const { listen } = await import("@tauri-apps/api/event");
  await listen(name, () => cb());
}

/** Turns an error from a command into words. */
export function message(e: unknown): string {
  return typeof e === "string" ? e : e instanceof Error ? e.message : "Something went wrong.";
}
