import "./style.css";
import { call, inTauri, message, onEvent, onState, type LiveStatus, type Profile, type ProfileInput, type Snapshot, type Unlinked } from "./api";
import { CAPTION, I, PROFILE_COLORS, PROFILE_ICONS } from "./icons";
import { formatBytes, keyEventToShortcut, matches, statusWord } from "./model";

const isSwitcher = new URLSearchParams(location.search).get("view") === "switcher";
const app = document.getElementById("app")!;

let snap: Snapshot | null = null;
let sizes: Record<string, number> = {};
let query = "";

// ───────── Theme (System, Light, Dark) ─────────

type Theme = "system" | "light" | "dark";
const THEME_KEY = "peripheral.theme";
const lightQuery = window.matchMedia("(prefers-color-scheme: light)");

function theme(): Theme {
  const t = localStorage.getItem(THEME_KEY);
  return t === "light" || t === "dark" ? t : "system";
}

function applyTheme() {
  const t = theme();
  const light = t === "light" || (t === "system" && lightQuery.matches);
  document.documentElement.dataset.theme = light ? "light" : "dark";
  if (inTauri) {
    import("@tauri-apps/api/window").then(({ getCurrentWindow }) => getCurrentWindow().setTheme(t === "system" ? null : t).catch(() => {}));
  }
}
lightQuery.addEventListener("change", applyTheme);
window.addEventListener("storage", (e) => e.key === THEME_KEY && applyTheme());
applyTheme();

// ───────── Small helpers ─────────

function esc(s: string): string {
  return s.replace(/[&<>"']/g, (c) => ({ "&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;", "'": "&#39;" })[c]!);
}

function h<T extends HTMLElement = HTMLElement>(html: string): T {
  const t = document.createElement("template");
  t.innerHTML = html.trim();
  return t.content.firstElementChild as T;
}

function tile(p: Profile, size = "") {
  return `<span class="tile c-${esc(p.color)} ${size}" aria-hidden="true">${PROFILE_ICONS[p.icon]?.svg ?? PROFILE_ICONS.spark.svg}</span>`;
}

const live = (id: string): LiveStatus => snap?.live[id] ?? { state: "stopped", processes: 0, hasWindow: false, error: null };

const toastLive = h(`<div id="toast-live" class="sr-only" aria-live="polite"></div>`);
document.body.append(toastLive);

function toast(text: string, kind: "ok" | "err" | "info" = "info") {
  let box = document.getElementById("toasts");
  if (!box) {
    box = h(`<div id="toasts"></div>`);
    document.body.append(box);
  }
  const t = h(`<div class="toast ${kind}" role="status"></div>`);
  t.textContent = text;
  box.append(t);
  toastLive.textContent = text;
  setTimeout(() => t.remove(), kind === "err" ? 7000 : 3500);
}

async function run(fn: () => Promise<unknown>, ok?: string) {
  try {
    await fn();
    if (ok) toast(ok, "ok");
  } catch (e) {
    toast(message(e), "err");
  }
}

// ───────── Menus ─────────

type MenuItem = { label: string; action: () => void; danger?: boolean; disabled?: boolean } | "sep";
let openMenu: { el: HTMLElement; anchor: HTMLElement } | null = null;

function closeMenu(focusAnchor = true) {
  if (!openMenu) return;
  openMenu.el.remove();
  openMenu.anchor.setAttribute("aria-expanded", "false");
  if (focusAnchor) openMenu.anchor.focus();
  openMenu = null;
}

function showMenu(anchor: HTMLElement, items: MenuItem[], label: string) {
  closeMenu(false);
  const el = h(`<div class="menu" role="menu" aria-label="${esc(label)}"></div>`);
  for (const it of items) {
    if (it === "sep") {
      el.append(h(`<div class="menu-sep" role="separator"></div>`));
      continue;
    }
    const b = h<HTMLButtonElement>(`<button type="button" class="menu-item${it.danger ? " danger" : ""}" role="menuitem" tabindex="-1"></button>`);
    b.textContent = it.label;
    b.disabled = !!it.disabled;
    b.addEventListener("click", () => {
      closeMenu();
      it.action();
    });
    el.append(b);
  }
  document.body.append(el);
  const r = anchor.getBoundingClientRect();
  const w = el.offsetWidth;
  const ht = el.offsetHeight;
  el.style.left = `${Math.max(8, Math.min(r.right - w, innerWidth - w - 8))}px`;
  el.style.top = `${r.bottom + ht + 12 > innerHeight ? Math.max(8, r.top - ht - 4) : r.bottom + 4}px`;
  anchor.setAttribute("aria-expanded", "true");
  openMenu = { el, anchor };
  const buttons = () => [...el.querySelectorAll<HTMLButtonElement>(".menu-item:not(:disabled)")];
  buttons()[0]?.focus();
  el.addEventListener("keydown", (e) => {
    const bs = buttons();
    const i = bs.indexOf(document.activeElement as HTMLButtonElement);
    if (e.key === "ArrowDown") bs[(i + 1) % bs.length]?.focus();
    else if (e.key === "ArrowUp") bs[(i - 1 + bs.length) % bs.length]?.focus();
    else if (e.key === "Home") bs[0]?.focus();
    else if (e.key === "End") bs[bs.length - 1]?.focus();
    else if (e.key === "Escape" || e.key === "Tab") closeMenu();
    else return;
    e.preventDefault();
  });
}

document.addEventListener("pointerdown", (e) => {
  if (openMenu && !openMenu.el.contains(e.target as Node) && !openMenu.anchor.contains(e.target as Node)) closeMenu(false);
});

// ───────── Dialogs ─────────

function dialog(title: string, body: string, wide = false): HTMLDialogElement {
  const d = h<HTMLDialogElement>(`
    <dialog class="dlg${wide ? " wide" : ""}" aria-labelledby="dlg-title">
      <form method="dialog" class="dlg-form">
        <header class="dlg-head"><h2 id="dlg-title"></h2>
          <button type="button" class="icon-btn" data-close aria-label="Close">${I.close}</button></header>
        <div class="dlg-body">${body}</div>
      </form>
    </dialog>`);
  d.querySelector("#dlg-title")!.textContent = title;
  d.querySelectorAll("[data-close]").forEach((b) => b.addEventListener("click", () => d.close()));
  d.addEventListener("close", () => {
    d.remove();
    lastFocus?.focus();
  });
  const lastFocus = document.activeElement as HTMLElement | null;
  document.body.append(d);
  d.showModal();
  return d;
}

function confirmDialog(title: string, text: string, confirm: string): Promise<boolean> {
  return new Promise((resolve) => {
    const d = dialog(
      title,
      `<p class="dlg-text"></p>
       <div class="dlg-foot"><button type="button" class="btn" data-cancel>Cancel</button>
       <button type="button" class="btn danger" data-ok></button></div>`,
    );
    d.querySelector(".dlg-text")!.textContent = text;
    d.querySelector("[data-ok]")!.textContent = confirm;
    let answer = false;
    d.querySelector("[data-cancel]")!.addEventListener("click", () => d.close());
    d.querySelector("[data-ok]")!.addEventListener("click", () => {
      answer = true;
      d.close();
    });
    d.addEventListener("close", () => resolve(answer));
    (d.querySelector("[data-cancel]") as HTMLElement).focus();
  });
}

/** A field that records a shortcut when focused and a key chord is pressed. */
function shortcutField(input: HTMLInputElement, clear: HTMLButtonElement, value: string | null) {
  input.value = value ?? "";
  input.placeholder = "Click, then press a shortcut";
  input.addEventListener("keydown", (e) => {
    if (e.key === "Tab") return;
    e.preventDefault();
    if ((e.key === "Backspace" || e.key === "Delete") && !e.ctrlKey && !e.altKey) {
      input.value = "";
      return;
    }
    if (e.key === "Escape") {
      input.blur();
      return;
    }
    const s = keyEventToShortcut(e);
    if (s) input.value = s;
  });
  clear.addEventListener("click", () => {
    input.value = "";
    input.focus();
  });
}

// ───────── Main view ─────────

function renderShell() {
  app.innerHTML = `
    <header class="topbar" data-tauri-drag-region>
      <div class="brand" data-tauri-drag-region><img src="/app-icon.svg" alt="" width="24" height="24" /><span data-tauri-drag-region>Peripheral</span></div>
      <label class="search"><span class="sr-only">Search profiles</span>${I.search}
        <input id="search" placeholder="Search profiles" autocomplete="off" spellcheck="false" aria-keyshortcuts="/ Control+F" />
        <kbd class="search-key" aria-hidden="true">/</kbd></label>
      <button type="button" id="app-menu-btn" class="icon-btn" aria-haspopup="menu" aria-expanded="false" aria-label="Peripheral menu" title="Peripheral menu">${I.menu}</button>
      <div class="win-ctrls">
        <button type="button" class="win-btn" data-win="min" title="Minimize" tabindex="-1">${CAPTION.min}</button>
        <button type="button" class="win-btn" data-win="max" title="Maximize" tabindex="-1">${CAPTION.max}</button>
        <button type="button" class="win-btn close" data-win="close" title="Close" tabindex="-1">${CAPTION.close}</button>
      </div>
    </header>
    <div id="banners"></div>
    <main class="content">
      <div class="toolbar">
        <h1>Profiles</h1>
        <span id="count" class="muted" aria-live="polite"></span>
        <span class="grow"></span>
        <button type="button" class="btn primary" id="new-profile">${I.plus}<span>New profile</span></button>
      </div>
      <div id="grid" class="grid" role="list" aria-label="Profiles" aria-busy="true"></div>
    </main>`;

  const search = app.querySelector<HTMLInputElement>("#search")!;
  search.addEventListener("input", () => {
    query = search.value;
    renderGrid();
  });
  search.addEventListener("keydown", (e) => {
    if (e.key === "Escape") {
      search.value = "";
      query = "";
      renderGrid();
    }
  });
  document.addEventListener("keydown", (e) => {
    if (document.querySelector("dialog[open]") || openMenu) return;
    const typing = (e.target as HTMLElement).closest("input, textarea");
    if ((e.key === "/" && !typing) || (e.key.toLowerCase() === "f" && e.ctrlKey)) {
      e.preventDefault();
      search.focus();
    } else if (e.key.toLowerCase() === "n" && e.ctrlKey) {
      e.preventDefault();
      profileDialog(null);
    }
  });
  app.querySelector("#new-profile")!.addEventListener("click", () => profileDialog(null));
  const menuBtn = app.querySelector<HTMLButtonElement>("#app-menu-btn")!;
  menuBtn.addEventListener("click", () =>
    showMenu(
      menuBtn,
      [
        { label: "New profile…", action: () => profileDialog(null) },
        { label: "Switch profile…", action: () => call("show_switcher") },
        "sep",
        { label: "Data folders…", action: () => dataDialog() },
        { label: "Settings…", action: () => settingsDialog() },
        "sep",
        { label: "Quit Peripheral", action: () => call("quit") },
      ],
      "Peripheral menu",
    ),
  );
  app.querySelectorAll<HTMLButtonElement>("[data-win]").forEach((b) =>
    b.addEventListener("click", async () => {
      if (!inTauri) return;
      const { getCurrentWindow } = await import("@tauri-apps/api/window");
      const w = getCurrentWindow();
      if (b.dataset.win === "min") w.minimize();
      else if (b.dataset.win === "max") w.toggleMaximize();
      else w.close();
    }),
  );
}

function renderBanners() {
  const box = app.querySelector("#banners")!;
  box.innerHTML = "";
  if (!snap) return;
  const banner = (kind: "warn" | "info", text: string, buttons: [string, () => void][] = []) => {
    const b = h(`<div class="banner ${kind}" role="status">${kind === "warn" ? I.warn : I.info}<span class="banner-text"></span></div>`);
    b.querySelector(".banner-text")!.textContent = text;
    for (const [label, fn] of buttons) {
      const btn = h<HTMLButtonElement>(`<button type="button" class="btn small"></button>`);
      btn.textContent = label;
      btn.addEventListener("click", fn);
      b.append(btn);
    }
    box.append(b);
  };
  if (!snap.claude.path) {
    banner("warn", snap.claude.problem ?? "Claude Desktop wasn't found.", [
      ["Look again", () => run(() => call("redetect"))],
      ["Choose Claude.exe…", chooseClaude],
    ]);
  }
  for (const e of snap.hotkeyErrors) banner("warn", e, [["Settings…", () => settingsDialog()]]);
  if (snap.overThreshold) {
    banner("info", `${snap.running} profiles are running, more than the ${snap.settings.resourceThreshold} you set. Each one uses its own memory.`, [["Change limit…", () => settingsDialog()]]);
  }
  for (const o of snap.orphans) {
    banner("info", `Claude is running from a data folder no profile has: ${o}`, [["Add as profile…", () => adoptDialog(o)]]);
  }
}

function renderGrid() {
  const grid = app.querySelector<HTMLElement>("#grid");
  if (!grid || !snap) return;
  grid.setAttribute("aria-busy", "false");
  const shown = snap.profiles.filter((p) => matches(p, query));
  const n = snap.profiles.length;
  app.querySelector("#count")!.textContent = `${n} ${n === 1 ? "profile" : "profiles"} · ${snap.running} running`;
  const focusedId = (document.activeElement as HTMLElement | null)?.closest<HTMLElement>("[data-id]")?.dataset.id;
  const focusedRole = (document.activeElement as HTMLElement | null)?.dataset.role;
  grid.innerHTML = "";
  if (!shown.length) {
    const empty = h(`<div class="empty"><p>No profile matches “<span></span>”.</p><button type="button" class="btn">Clear search</button></div>`);
    empty.querySelector("span")!.textContent = query;
    empty.querySelector("button")!.addEventListener("click", () => {
      query = "";
      (app.querySelector("#search") as HTMLInputElement).value = "";
      renderGrid();
    });
    grid.append(empty);
    return;
  }
  for (const p of shown) grid.append(card(p));
  if (focusedId) grid.querySelector<HTMLElement>(`[data-id="${CSS.escape(focusedId)}"] [data-role="${focusedRole ?? "open"}"]`)?.focus();
}

function card(p: Profile): HTMLElement {
  const l = live(p.id);
  const word = statusWord(l.state);
  const busy = l.state === "starting";
  const running = l.state === "running";
  const c = h(`
    <div class="card" role="listitem" data-id="${esc(p.id)}">
      <div class="card-top">
        ${tile(p)}
        <div class="card-title">
          <div class="card-name"><span class="name"></span>${p.isDefault ? `<span class="badge">As installed</span>` : ""}</div>
          <div class="status s-${l.state}"><span class="dot" aria-hidden="true"></span><span class="status-word">${word}</span>${
            running && l.processes ? `<span class="muted"> · ${l.processes} processes</span>` : ""
          }</div>
        </div>
        <button type="button" class="icon-btn more" data-role="more" aria-haspopup="menu" aria-expanded="false" title="More actions">${I.more}</button>
      </div>
      <p class="card-error hidden"></p>
      <dl class="card-meta">
        <div><dt>${I.keyboard}<span class="sr-only">Shortcut</span></dt><dd class="hotkey"></dd></div>
        <div><dt>${I.disk}<span class="sr-only">Disk use</span></dt><dd class="size"></dd></div>
      </dl>
      <div class="card-actions">
        <button type="button" class="btn ${running ? "" : "primary"}" data-role="open" ${busy ? "disabled" : ""}>${running ? "Focus" : busy ? "Starting…" : "Open"}</button>
        ${running ? `<button type="button" class="btn" data-role="stop">Stop</button>` : ""}
      </div>
    </div>`);
  c.querySelector(".name")!.textContent = p.name;
  c.querySelector(".more")!.setAttribute("aria-label", `More actions for ${p.name}`);
  c.querySelector(".hotkey")!.innerHTML = p.hotkey ? p.hotkey.split("+").map((k) => `<kbd>${esc(k)}</kbd>`).join("<span class=plus>+</span>") : `<span class="muted">No shortcut</span>`;
  c.querySelector(".size")!.textContent = sizes[p.id] != null ? formatBytes(sizes[p.id]) : "…";
  if (l.error) {
    const e = c.querySelector(".card-error")!;
    e.textContent = l.error;
    e.classList.remove("hidden");
  }
  c.querySelector<HTMLButtonElement>("[data-role=open]")!.addEventListener("click", () => run(() => call("launch", { id: p.id })));
  c.querySelector("[data-role=stop]")?.addEventListener("click", () => run(() => call("stop", { id: p.id })));
  const more = c.querySelector<HTMLButtonElement>(".more")!;
  more.addEventListener("click", () => showMenu(more, cardMenu(p), `${p.name} actions`));
  c.addEventListener("contextmenu", (e) => {
    e.preventDefault();
    showMenu(more, cardMenu(p), `${p.name} actions`);
  });
  return c;
}

function cardMenu(p: Profile): MenuItem[] {
  const l = live(p.id);
  const running = l.state === "running";
  const idx = snap!.profiles.findIndex((x) => x.id === p.id);
  const items: MenuItem[] = [
    { label: running ? "Focus" : "Open", action: () => run(() => call("launch", { id: p.id })) },
    { label: "Restart", disabled: !running, action: () => run(() => call("restart", { id: p.id })) },
    { label: "Stop", disabled: !running, action: () => run(() => call("stop", { id: p.id })) },
    "sep",
    { label: p.isDefault ? "Edit appearance…" : "Edit profile…", action: () => profileDialog(p) },
    { label: "MCP servers…", action: () => mcpDialog(p) },
    { label: "Open Claude Code terminal", action: () => run(() => call("open_terminal", { id: p.id })) },
    { label: "Open data folder", action: () => run(() => call("open_data_folder", { id: p.id })) },
  ];
  if (!p.isDefault) {
    items.push(
      "sep",
      { label: "Move up", disabled: idx <= 1, action: () => run(() => call("move_profile", { id: p.id, by: -1 })) },
      { label: "Move down", disabled: idx >= snap!.profiles.length - 1, action: () => run(() => call("move_profile", { id: p.id, by: 1 })) },
      "sep",
      { label: "Delete profile…", danger: true, action: () => deleteProfile(p) },
    );
  }
  return items;
}

async function deleteProfile(p: Profile) {
  if (live(p.id).state === "running") {
    toast("Stop this profile before deleting it.", "err");
    return;
  }
  const ok = await confirmDialog(
    `Delete ${p.name}?`,
    `Peripheral forgets this profile. Its data folder (login, history, settings) is kept, so you can reattach it from Data folders or delete it there for good.`,
    "Delete profile",
  );
  if (ok) run(() => call("delete_profile", { id: p.id }), `${p.name} was deleted. Its data folder was kept.`);
}

// ───────── Profile editor ─────────

function profileDialog(p: Profile | null) {
  const isNew = !p;
  const others = snap!.profiles;
  const d = dialog(
    isNew ? "New profile" : p!.isDefault ? "Default profile" : `Edit ${p!.name}`,
    `
    <label class="field"><span class="label">Name</span><input id="f-name" maxlength="30" autocomplete="off" spellcheck="false" /></label>
    <fieldset class="field"><legend class="label">Icon</legend><div class="choices icons" role="radiogroup" aria-label="Icon"></div></fieldset>
    <fieldset class="field"><legend class="label">Colour</legend><div class="choices colors" role="radiogroup" aria-label="Colour"></div></fieldset>
    <div class="field"><label class="label" for="f-hotkey">Shortcut</label>
      <div class="row"><input id="f-hotkey" readonly class="grow" /><button type="button" class="btn" id="f-hotkey-clear">Clear</button></div>
      <p class="hint">Focuses this profile from anywhere, or opens it if it isn't running.</p></div>
    ${
      isNew
        ? `<label class="field"><span class="label">Copy MCP servers from</span><select id="f-copy"><option value="">Nothing, start empty</option>${others
            .map((o) => `<option value="${esc(o.id)}">${esc(o.name)}</option>`)
            .join("")}</select><span class="hint">Only MCP servers are copied, never the login.</span></label>`
        : ""
    }
    <div class="checks">
      <label class="check"><input type="checkbox" id="f-startup" /> Open when Peripheral starts</label>
      <label class="check"><input type="checkbox" id="f-restart" /> Reopen it if it closes without Peripheral stopping it</label>
      <label class="check"><input type="checkbox" id="f-window" /> Remember its window position and size</label>
    </div>
    <p class="form-error hidden" role="alert"></p>
    <div class="dlg-foot"><button type="button" class="btn" data-close>Cancel</button><button type="submit" class="btn primary" id="f-save">${isNew ? "Create profile" : "Save"}</button></div>`,
  );
  const name = d.querySelector<HTMLInputElement>("#f-name")!;
  name.value = p?.name ?? "";
  if (p?.isDefault) {
    name.disabled = true;
    name.title = "The default profile is Claude as installed; its name doesn't change.";
  }
  let icon = p?.icon ?? Object.keys(PROFILE_ICONS)[(others.length + 1) % 8];
  let color = p?.color ?? Object.keys(PROFILE_COLORS)[others.length % 6];
  const radios = (box: Element, entries: [string, string, string][], current: () => string, set: (v: string) => void) => {
    const draw = () => {
      box.innerHTML = "";
      for (const [value, label, inner] of entries) {
        const on = value === current();
        const b = h<HTMLButtonElement>(`<button type="button" role="radio" class="choice" aria-checked="${on}" tabindex="${on ? 0 : -1}" title="${esc(label)}" aria-label="${esc(label)}">${inner}</button>`);
        b.addEventListener("click", () => {
          set(value);
          draw();
          (box.querySelector('[aria-checked="true"]') as HTMLElement).focus();
        });
        box.append(b);
      }
    };
    box.addEventListener("keydown", (e) => {
      const k = (e as KeyboardEvent).key;
      const step = k === "ArrowRight" || k === "ArrowDown" ? 1 : k === "ArrowLeft" || k === "ArrowUp" ? -1 : 0;
      if (!step) return;
      e.preventDefault();
      const i = entries.findIndex(([v]) => v === current());
      set(entries[(i + step + entries.length) % entries.length][0]);
      draw();
      (box.querySelector('[aria-checked="true"]') as HTMLElement).focus();
    });
    draw();
  };
  const drawIcons = () =>
    radios(d.querySelector(".icons")!, Object.entries(PROFILE_ICONS).map(([k, v]) => [k, v.label, `<span class="tile c-${esc(color)} small">${v.svg}</span>`]), () => icon, (v) => (icon = v));
  drawIcons();
  radios(
    d.querySelector(".colors")!,
    Object.entries(PROFILE_COLORS).map(([k, v]) => [k, v, `<span class="swatch c-${k}"></span>`]),
    () => color,
    (v) => {
      color = v;
      drawIcons();
    },
  );
  const hotkey = d.querySelector<HTMLInputElement>("#f-hotkey")!;
  shortcutField(hotkey, d.querySelector("#f-hotkey-clear")!, p?.hotkey ?? null);
  const startup = d.querySelector<HTMLInputElement>("#f-startup")!;
  const restart = d.querySelector<HTMLInputElement>("#f-restart")!;
  const win = d.querySelector<HTMLInputElement>("#f-window")!;
  startup.checked = p?.launchAtStartup ?? false;
  restart.checked = p?.restartOnCrash ?? false;
  win.checked = p?.rememberWindow ?? true;
  const err = d.querySelector<HTMLElement>(".form-error")!;
  d.querySelector("form")!.addEventListener("submit", async (e) => {
    e.preventDefault();
    const input: ProfileInput = {
      name: name.value,
      icon,
      color,
      hotkey: hotkey.value || null,
      launchAtStartup: startup.checked,
      restartOnCrash: restart.checked,
      rememberWindow: win.checked,
    };
    try {
      if (isNew) {
        const copy = d.querySelector<HTMLSelectElement>("#f-copy")?.value || null;
        await call("create_profile", { input, copyToolsFrom: copy });
        toast(`${input.name.trim()} is ready. Open it to sign in.`, "ok");
      } else {
        await call("update_profile", { id: p!.id, input });
      }
      d.close();
    } catch (x) {
      err.textContent = message(x);
      err.classList.remove("hidden");
    }
  });
  (p?.isDefault ? d.querySelector<HTMLElement>('.icons [aria-checked="true"]')! : name).focus();
}

// ───────── MCP servers ─────────

async function mcpDialog(p: Profile) {
  let text: string;
  try {
    text = await call<string>("get_mcp", { id: p.id });
  } catch (e) {
    toast(message(e), "err");
    return;
  }
  const d = dialog(
    `MCP servers: ${p.name}`,
    `<p class="hint">Claude Desktop reads these from <code>claude_desktop_config.json</code> in this profile's data folder. Restart the profile after saving.</p>
     <textarea id="m-text" class="code" spellcheck="false" aria-label="MCP config (JSON)"></textarea>
     <p class="m-check" aria-live="polite"></p>
     <div class="dlg-foot">${p.isDefault ? "" : `<button type="button" class="btn" id="m-copy">Copy from default profile</button>`}<span class="grow"></span>
       <button type="button" class="btn" data-close>Cancel</button><button type="submit" class="btn primary">Save</button></div>`,
    true,
  );
  const ta = d.querySelector<HTMLTextAreaElement>("#m-text")!;
  const check = d.querySelector<HTMLElement>(".m-check")!;
  ta.value = text;
  const validate = () => {
    try {
      const v = JSON.parse(ta.value);
      const n = v && typeof v === "object" && v.mcpServers && typeof v.mcpServers === "object" ? Object.keys(v.mcpServers).length : 0;
      check.className = "m-check ok";
      check.textContent = `Valid JSON · ${n} ${n === 1 ? "server" : "servers"}`;
      return true;
    } catch (e) {
      check.className = "m-check err";
      check.textContent = `Not valid JSON yet: ${message(e)}`;
      return false;
    }
  };
  ta.addEventListener("input", validate);
  validate();
  d.querySelector("#m-copy")?.addEventListener("click", async () => {
    try {
      const def = JSON.parse(await call<string>("get_mcp", { id: "default" }));
      let cur: Record<string, unknown> = {};
      try {
        cur = JSON.parse(ta.value);
      } catch {
        /* replace an unparsable draft */
      }
      cur.mcpServers = def.mcpServers ?? {};
      ta.value = JSON.stringify(cur, null, 2) + "\n";
      validate();
      toast("Copied the default profile's MCP servers. Save to keep them.");
    } catch (e) {
      toast(message(e), "err");
    }
  });
  d.querySelector("form")!.addEventListener("submit", async (e) => {
    e.preventDefault();
    if (!validate()) return;
    try {
      await call("set_mcp", { id: p.id, text: ta.value });
      d.close();
      toast(live(p.id).state === "running" ? `Saved. Restart ${p.name} to use the change.` : "Saved.", "ok");
    } catch (x) {
      check.className = "m-check err";
      check.textContent = message(x);
    }
  });
  ta.focus();
}

// ───────── Settings ─────────

async function chooseClaude() {
  if (!inTauri) return;
  const { open } = await import("@tauri-apps/plugin-dialog");
  const path = await open({ title: "Choose Claude.exe", multiple: false, directory: false, filters: [{ name: "Claude", extensions: ["exe"] }] });
  if (typeof path === "string") run(() => call("set_settings", { settings: { ...snap!.settings, claudePath: path } }), "Peripheral will use that Claude.exe.");
}

async function settingsDialog() {
  const s = snap!.settings;
  const autostart = await call<boolean>("get_autostart").catch(() => false);
  const kind = { msix: "Microsoft Store (MSIX) install", squirrel: "Per-user install", manual: "Chosen by you" } as Record<string, string>;
  const d = dialog(
    "Settings",
    `
    <section><h3 class="eyebrow">Appearance</h3>
      <div class="segmented" role="radiogroup" aria-label="Theme">${(["system", "light", "dark"] as Theme[])
        .map((t) => `<button type="button" role="radio" data-theme-opt="${t}" aria-checked="${theme() === t}">${t[0].toUpperCase() + t.slice(1)}</button>`)
        .join("")}</div></section>
    <section><h3 class="eyebrow">Claude Desktop</h3>
      <p class="claude-found"></p><p class="mono muted claude-path"></p>
      <div class="row"><button type="button" class="btn" id="s-detect">Look again</button><button type="button" class="btn" id="s-choose">Choose Claude.exe…</button>${
        s.claudePath ? `<button type="button" class="btn" id="s-auto">Find it automatically</button>` : ""
      }</div></section>
    <section><h3 class="eyebrow">Startup and tray</h3>
      <label class="check"><input type="checkbox" id="s-autostart" /> Start Peripheral when you sign in to Windows</label>
      <label class="check"><input type="checkbox" id="s-tray" /> Keep running in the tray when the window is closed</label></section>
    <section><h3 class="eyebrow">Switcher</h3>
      <div class="field"><label class="label" for="s-hotkey">Shortcut that opens the profile switcher</label>
      <div class="row"><input id="s-hotkey" readonly class="grow" /><button type="button" class="btn" id="s-hotkey-clear">Clear</button></div></div></section>
    <section><h3 class="eyebrow">Resource warning</h3>
      <label class="field inline"><span>Warn when more than</span><input type="number" id="s-limit" min="1" max="50" /><span>profiles run</span></label>
      <p class="hint">Only a warning: nothing is stopped. The default profile doesn't count.</p></section>
    <p class="form-error hidden" role="alert"></p>
    <div class="dlg-foot"><button type="button" class="btn" data-close>Cancel</button><button type="submit" class="btn primary">Save</button></div>`,
  );
  const showClaude = () => {
    const c = snap!.claude;
    d.querySelector(".claude-found")!.textContent = c.path ? `Found: ${kind[c.kind ?? ""] ?? "Claude"}${c.version ? `, version ${c.version}` : ""}.` : c.problem ?? "Not found.";
    d.querySelector(".claude-path")!.textContent = c.path ?? "";
  };
  showClaude();
  d.querySelectorAll<HTMLButtonElement>("[data-theme-opt]").forEach((b) =>
    b.addEventListener("click", () => {
      localStorage.setItem(THEME_KEY, b.dataset.themeOpt!);
      applyTheme();
      d.querySelectorAll("[data-theme-opt]").forEach((x) => x.setAttribute("aria-checked", String(x === b)));
    }),
  );
  d.querySelector("#s-detect")!.addEventListener("click", async () => {
    await run(() => call("redetect"));
    showClaude();
  });
  d.querySelector("#s-choose")!.addEventListener("click", () => chooseClaude().then(showClaude));
  d.querySelector("#s-auto")?.addEventListener("click", () => run(() => call("set_settings", { settings: { ...snap!.settings, claudePath: null } }), "Peripheral will find Claude by itself."));
  const auto = d.querySelector<HTMLInputElement>("#s-autostart")!;
  const tray = d.querySelector<HTMLInputElement>("#s-tray")!;
  const limit = d.querySelector<HTMLInputElement>("#s-limit")!;
  const hk = d.querySelector<HTMLInputElement>("#s-hotkey")!;
  auto.checked = autostart;
  tray.checked = s.closeToTray;
  limit.value = String(s.resourceThreshold);
  shortcutField(hk, d.querySelector("#s-hotkey-clear")!, s.switcherHotkey);
  const err = d.querySelector<HTMLElement>(".form-error")!;
  d.querySelector("form")!.addEventListener("submit", async (e) => {
    e.preventDefault();
    try {
      await call("set_settings", {
        settings: { ...snap!.settings, closeToTray: tray.checked, switcherHotkey: hk.value || null, resourceThreshold: Math.max(1, Math.min(50, Number(limit.value) || 4)) },
      });
      if (auto.checked !== autostart) await call("set_autostart", { on: auto.checked });
      d.close();
      toast("Settings saved.", "ok");
    } catch (x) {
      err.textContent = message(x);
      err.classList.remove("hidden");
    }
  });
}

// ───────── Data folders: export, import, unlinked folders ─────────

async function dataDialog() {
  const d = dialog(
    "Data folders",
    `
    <section><h3 class="eyebrow">Disk use</h3><ul class="usage"></ul></section>
    <section><h3 class="eyebrow">Unlinked folders</h3>
      <p class="hint">Data folders of deleted profiles. Reattach one to get its login and history back, or delete it for good.</p>
      <ul class="unlinked" aria-busy="true"></ul></section>
    <section><h3 class="eyebrow">Export and import</h3>
      <p class="hint">An export has each profile's name, look and options. It never has logins or conversations: to move those, copy the data folders yourself.</p>
      <div class="row"><button type="button" class="btn" id="d-export">Export profiles…</button><button type="button" class="btn" id="d-import">Import profiles…</button></div></section>
    <div class="dlg-foot"><button type="button" class="btn primary" data-close>Done</button></div>`,
    true,
  );
  const usage = d.querySelector(".usage")!;
  for (const p of snap!.profiles) {
    const li = h(`<li class="usage-row">${tile(p, "small")}<span class="grow name"></span><span class="size mono"></span><button type="button" class="btn small">Open folder</button></li>`);
    li.querySelector(".name")!.textContent = p.name;
    li.querySelector(".size")!.textContent = sizes[p.id] != null ? formatBytes(sizes[p.id]) : "…";
    li.querySelector("button")!.addEventListener("click", () => run(() => call("open_data_folder", { id: p.id })));
    usage.append(li);
  }
  const list = d.querySelector<HTMLElement>(".unlinked")!;
  const drawUnlinked = async () => {
    const items = await call<Unlinked[]>("list_unlinked").catch(() => []);
    list.setAttribute("aria-busy", "false");
    list.innerHTML = items.length ? "" : `<li class="muted">None. Every Peripheral data folder belongs to a profile.</li>`;
    for (const u of items) {
      const li = h(`<li class="usage-row"><span class="grow"><span class="name"></span><br><span class="mono muted path"></span></span><span class="size mono"></span>
        <button type="button" class="btn small" data-a="attach">Reattach…</button><button type="button" class="btn small" data-a="delete">Delete…</button></li>`);
      li.querySelector(".name")!.textContent = u.name;
      li.querySelector(".path")!.textContent = u.path;
      li.querySelector(".size")!.textContent = formatBytes(u.size);
      li.querySelector("[data-a=attach]")!.addEventListener("click", () => adoptDialog(u.path, u.name, drawUnlinked));
      li.querySelector("[data-a=delete]")!.addEventListener("click", async () => {
        const ok = await confirmDialog("Delete this folder for good?", `${u.path} and everything in it (a login, history and settings) will be deleted. This can't be undone.`, "Delete folder");
        if (ok) await run(() => call("delete_unlinked", { path: u.path }), "Folder deleted.");
        drawUnlinked();
      });
      list.append(li);
    }
  };
  drawUnlinked();
  d.querySelector("#d-export")!.addEventListener("click", async () => {
    if (!inTauri) return;
    const { save } = await import("@tauri-apps/plugin-dialog");
    const path = await save({ title: "Export profiles", defaultPath: "peripheral-profiles.json", filters: [{ name: "JSON", extensions: ["json"] }] });
    if (path) run(async () => toast(`Exported ${await call<number>("export_profiles", { path })} profiles.`, "ok"));
  });
  d.querySelector("#d-import")!.addEventListener("click", async () => {
    if (!inTauri) return;
    const { open } = await import("@tauri-apps/plugin-dialog");
    const path = await open({ title: "Import profiles", multiple: false, directory: false, filters: [{ name: "JSON", extensions: ["json"] }] });
    if (typeof path === "string") run(async () => toast(`Imported ${await call<number>("import_profiles", { path })} profiles.`, "ok"));
  });
}

function adoptDialog(path: string, suggested = "", after?: () => void) {
  const d = dialog(
    "Add as profile",
    `<p class="hint">A profile will use this data folder, with whatever login and history it has:</p><p class="mono muted path"></p>
     <label class="field"><span class="label">Name</span><input id="a-name" maxlength="30" autocomplete="off" /></label>
     <p class="form-error hidden" role="alert"></p>
     <div class="dlg-foot"><button type="button" class="btn" data-close>Cancel</button><button type="submit" class="btn primary">Add profile</button></div>`,
  );
  d.querySelector(".path")!.textContent = path;
  const name = d.querySelector<HTMLInputElement>("#a-name")!;
  name.value = suggested.replace(/-/g, " ").replace(/^\w/, (c) => c.toUpperCase());
  d.querySelector("form")!.addEventListener("submit", async (e) => {
    e.preventDefault();
    try {
      await call("reattach", { path, name: name.value });
      d.close();
      toast("Profile added.", "ok");
      after?.();
    } catch (x) {
      const err = d.querySelector<HTMLElement>(".form-error")!;
      err.textContent = message(x);
      err.classList.remove("hidden");
    }
  });
  name.focus();
  name.select();
}

// ───────── Switcher window ─────────

function renderSwitcher() {
  document.body.classList.add("switcher");
  app.innerHTML = `
    <div class="sw">
      <label class="search sw-search"><span class="sr-only">Switch to profile</span>${I.search}
        <input id="sw-q" placeholder="Switch to profile…" autocomplete="off" spellcheck="false" role="combobox" aria-controls="sw-list" aria-expanded="true" /></label>
      <ul id="sw-list" role="listbox" aria-label="Profiles"></ul>
      <p class="sw-hint muted"><kbd>↑</kbd><kbd>↓</kbd> move · <kbd>Enter</kbd> switch · <kbd>Esc</kbd> close</p>
    </div>`;
  const q = app.querySelector<HTMLInputElement>("#sw-q")!;
  const list = app.querySelector<HTMLElement>("#sw-list")!;
  let sel = 0;
  let shown: Profile[] = [];
  const hide = () => call("hide_switcher");
  const choose = (p: Profile | undefined) => {
    if (!p) return;
    hide();
    run(() => call("launch", { id: p.id }));
  };
  const draw = () => {
    shown = (snap?.profiles ?? []).filter((p) => matches(p, q.value));
    sel = Math.min(sel, Math.max(0, shown.length - 1));
    list.innerHTML = "";
    shown.forEach((p, i) => {
      const l = live(p.id);
      const li = h(`<li role="option" id="sw-${i}" aria-selected="${i === sel}" class="sw-item">${tile(p, "small")}<span class="grow name"></span>
        <span class="status s-${l.state}"><span class="dot" aria-hidden="true"></span>${statusWord(l.state)}</span>${p.hotkey ? `<kbd>${esc(p.hotkey)}</kbd>` : ""}</li>`);
      li.querySelector(".name")!.textContent = p.name;
      li.addEventListener("click", () => choose(p));
      list.append(li);
    });
    if (!shown.length) list.innerHTML = `<li class="muted sw-empty">No profile matches.</li>`;
    q.setAttribute("aria-activedescendant", shown.length ? `sw-${sel}` : "");
    list.querySelector('[aria-selected="true"]')?.scrollIntoView({ block: "nearest" });
  };
  q.addEventListener("input", () => {
    sel = 0;
    draw();
  });
  q.addEventListener("keydown", (e) => {
    if (e.key === "ArrowDown") sel = (sel + 1) % Math.max(1, shown.length);
    else if (e.key === "ArrowUp") sel = (sel - 1 + shown.length) % Math.max(1, shown.length);
    else if (e.key === "Enter") return choose(shown[sel]);
    else if (e.key === "Escape") return void hide();
    else return;
    e.preventDefault();
    draw();
  });
  window.addEventListener("blur", () => inTauri && hide());
  const reset = () => {
    q.value = "";
    sel = 0;
    draw();
    q.focus();
  };
  onEvent("switcher-open", reset);
  q.focus();
  return draw;
}

// ───────── Start ─────────

async function refreshSizes() {
  try {
    sizes = await call<Record<string, number>>("disk_usage");
    renderGrid();
  } catch {
    /* sizes are a nicety */
  }
}

async function start() {
  const draw = isSwitcher ? renderSwitcher() : (renderShell(), null);
  const render = () => {
    if (draw) draw();
    else {
      renderBanners();
      renderGrid();
    }
  };
  await onState((s) => {
    const before = snap?.profiles.map((p) => p.id).join();
    snap = s;
    render();
    if (!isSwitcher && before !== s.profiles.map((p) => p.id).join()) refreshSizes();
  });
  snap = await call<Snapshot>("get_state");
  render();
  if (!isSwitcher) {
    refreshSizes();
    setInterval(refreshSizes, 60_000);
  }
}

start();
