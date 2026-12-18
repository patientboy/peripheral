// Pure helpers the interface uses, kept apart so they can be tested in plain Node.

export type StatusState = "running" | "starting" | "stopped" | "failed";

/** One word per state, everywhere. */
export function statusWord(s: StatusState): string {
  return { running: "Running", starting: "Starting…", stopped: "Stopped", failed: "Couldn't start" }[s];
}

export function formatBytes(n: number): string {
  if (n < 1000) return `${n} B`;
  const units = ["KB", "MB", "GB", "TB"];
  let v = n;
  let i = -1;
  do {
    v /= 1000;
    i++;
  } while (v >= 1000 && i < units.length - 1);
  return `${v >= 100 ? Math.round(v) : v.toFixed(1)} ${units[i]}`;
}

/** Does a profile match the search text (name, or shortcut)? */
export function matches(p: { name: string; hotkey: string | null }, q: string): boolean {
  const t = q.trim().toLowerCase();
  if (!t) return true;
  return p.name.toLowerCase().includes(t) || (p.hotkey ?? "").toLowerCase().includes(t);
}

const NAMED: Record<string, string> = {
  " ": "Space",
  ArrowUp: "Up",
  ArrowDown: "Down",
  ArrowLeft: "Left",
  ArrowRight: "Right",
  Enter: "Enter",
  Backquote: "`",
};

/**
 * Turns a key press into a shortcut such as "Ctrl+Alt+1", or null while only modifiers are held
 * or no modifier is (a global shortcut without one would take the key from every app).
 */
export function keyEventToShortcut(e: { key: string; code: string; ctrlKey: boolean; altKey: boolean; shiftKey: boolean; metaKey: boolean }): string | null {
  if (["Control", "Alt", "Shift", "Meta", "OS"].includes(e.key)) return null;
  const mods: string[] = [];
  if (e.ctrlKey) mods.push("Ctrl");
  if (e.altKey) mods.push("Alt");
  if (e.shiftKey) mods.push("Shift");
  if (e.metaKey) mods.push("Super");
  if (!mods.length || (mods.length === 1 && mods[0] === "Shift")) return null;
  let key: string;
  if (/^Key[A-Z]$/.test(e.code)) key = e.code.slice(3);
  else if (/^Digit[0-9]$/.test(e.code)) key = e.code.slice(5);
  else if (/^F([1-9]|1[0-9]|2[0-4])$/.test(e.code)) key = e.code;
  else if (e.code in NAMED) key = NAMED[e.code];
  else if (e.key in NAMED) key = NAMED[e.key];
  else return null;
  return [...mods, key].join("+");
}
