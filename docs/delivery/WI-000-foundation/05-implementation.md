# WI-000 Foundation: implementation

The first version of Peripheral, built from the owner's request: an app called Peripheral, in the
design premises of the Glance repository, that manages several Claude Desktop logins, modelled on
the feature set of an existing Windows tool for Claude profiles (without its paid tiers).

## What was built

- Rust core (`src-tauri/src/`): `profiles.rs` (store, validation, folders, import), `claude.rs`
  (finding Claude.exe, launching per profile, grouping running processes by `--user-data-dir`),
  `winctl.rs` (window title, focus, placement; Windows only), `system.rs` (MCP config, folder
  sizes, unlinked folders, the Claude Code terminal), `lib.rs` (commands, the 1.5 s poll, tray,
  global shortcuts, switcher window, start at sign-in).
- Interface (`src/`): profile cards, profile editor, MCP editor, settings, data folders, the
  switcher window, banners and toasts; `model.ts` for the testable helpers; `mock.ts` for the
  browser preview.
- Process: `.claude/` agents, skills and pipeline tool adapted from Glance; CI (`checks.yml`,
  `build.yml`).

## Left out on purpose

Licensing and tiers (a personal tool). Backlog: attention badge, sessions board and notifications,
QuickPrompt and QuickAsk, Do Not Disturb, Claude Code MCP editing, languages.

## How it was checked

| Check | Where | Result |
|---|---|---|
| `cargo test --lib` (19 tests) | Linux | passed |
| `cargo clippy --all-targets -- -D warnings` | Linux | passed |
| `cargo clippy --target x86_64-pc-windows-msvc -- -D warnings` (Windows-only code) | Linux, cross-check | passed |
| `npm run typecheck`, `npm test`, `npm run test:pipeline`, `npm run build` | Linux | passed |
| Browser preview, Dark and Light, main view, menus, dialogs, switcher | Chrome, mocked commands | looked right, no console errors |
| A real Claude Desktop on Windows | — | **not tested** (backlog QA-01) |

No independent review (code, security, UX) ran on this change: it is reported missing.
