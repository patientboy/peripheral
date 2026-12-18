// The interface's pure helpers (src/model.ts): plain Node, no dependency.
import { test } from "node:test";
import assert from "node:assert/strict";
import { formatBytes, keyEventToShortcut, matches, statusWord } from "../src/model.ts";

const key = (code, key, mods = {}) => ({ code, key, ctrlKey: false, altKey: false, shiftKey: false, metaKey: false, ...mods });

test("shortcuts need a modifier other than Shift alone", () => {
  assert.equal(keyEventToShortcut(key("KeyA", "a")), null);
  assert.equal(keyEventToShortcut(key("KeyA", "A", { shiftKey: true })), null);
  assert.equal(keyEventToShortcut(key("ControlLeft", "Control", { ctrlKey: true })), null);
  assert.equal(keyEventToShortcut(key("Digit1", "1", { ctrlKey: true, altKey: true })), "Ctrl+Alt+1");
  assert.equal(keyEventToShortcut(key("KeyK", "k", { ctrlKey: true, shiftKey: true })), "Ctrl+Shift+K");
  assert.equal(keyEventToShortcut(key("Backquote", "`", { ctrlKey: true })), "Ctrl+`");
  assert.equal(keyEventToShortcut(key("F5", "F5", { altKey: true })), "Alt+F5");
  assert.equal(keyEventToShortcut(key("Space", " ", { ctrlKey: true, shiftKey: true })), "Ctrl+Shift+Space");
  // Keys the shortcut parser might not know are refused rather than guessed.
  assert.equal(keyEventToShortcut(key("IntlBackslash", "<", { ctrlKey: true })), null);
});

test("sizes read naturally", () => {
  assert.equal(formatBytes(512), "512 B");
  assert.equal(formatBytes(98_000_000), "98.0 MB");
  assert.equal(formatBytes(1_830_000_000), "1.8 GB");
  assert.equal(formatBytes(655_000_000), "655 MB");
});

test("search matches name or shortcut", () => {
  const p = { name: "Client research", hotkey: "Ctrl+Alt+3" };
  assert.ok(matches(p, ""));
  assert.ok(matches(p, " RESEARCH "));
  assert.ok(matches(p, "alt+3"));
  assert.ok(!matches(p, "work"));
});

test("one word per state", () => {
  assert.equal(statusWord("running"), "Running");
  assert.equal(statusWord("failed"), "Couldn't start");
});
