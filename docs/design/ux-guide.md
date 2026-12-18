# UX guide

How Peripheral looks and behaves, for anyone changing the interface. Short on purpose: patterns a
review settles get a line here. The tokens, palette and principles come from the owner's Glance
project (Genome / shadcn neutral palette with one signal colour); values are in `src/style.css`.

## Principles

- A quiet utility that mostly lives in the tray and a shortcut: dense, fast, plain words.
- Status is never colour alone: a dot always comes with a word, a profile colour with its name.
- One word per state, everywhere: "Running", "Starting…", "Stopped", "Couldn't start".
- Destructive actions say what is kept and what is lost, end in "…", and focus Cancel. Deleting a
  profile keeps its folder; deleting a folder is separate and says it can't be undone.
- Global shortcuts always include Ctrl, Alt or Super, so no app loses a plain key.

## Tokens

Dark is the default on `:root`, Light on `:root[data-theme="light"]`; System follows the OS.
Neutrals are zero-chroma; `--accent` (#fa3603) is the signal and is never text: focus ring and the
app mark only. Status: `--ok`, `--warn`, `--err`, `--info`, each with a `-tint`. Primary buttons
are monochrome (`--primary`).

Profile colours `--c-violet`, `--c-teal`, `--c-magenta`, `--c-olive`, `--c-indigo`, `--c-sienna`:
the first four are Glance's group colours; indigo and sienna were added for Peripheral at the
same lightness band. Used as the tile's glyph, border and a 14 % fill, always beside the name.

## Layout

- Top bar (drag region): app mark and name, search (`/` or Ctrl+F), ☰ menu, window buttons.
- Banners under the bar: Claude not found (warn), shortcut problems (warn), over the resource
  limit (info), a Claude instance with no profile (info). Each has its action as a button.
- Profiles as cards: tile, name, status line, shortcut and disk use, then Open (primary) or
  Focus and Stop. ⋯ (or right-click) holds every action in three groups: run it / set it up /
  order and delete, the destructive item last.
- Dialogs are native `<dialog>`: Escape closes, focus returns to what opened them.
- The switcher is its own small window: a search box over the list, Enter switches, Esc or
  clicking elsewhere closes.

## Focus and motion

- `:focus-visible`: 2 px signal outline, offset 2 px; inset inside menus.
- Radio groups (icon, colour, theme) are one tab stop with arrow keys.
- `prefers-reduced-motion: reduce`: no transitions, the "Starting…" dot doesn't pulse.

## Icons

Inline SVG, 24 grid, stroke 2, round caps and joins, `currentColor`, drawn as originals. Caption
glyphs: 12 grid, stroke 1.1. App icon: near-black rounded tile with three stacked window frames
and one signal disc (`public/app-icon.svg`, the source for `src-tauri/icons`).
