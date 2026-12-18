# Peripheral

A Windows desktop manager for Claude Desktop: several logins side by side, one profile each, with
the tray, global shortcuts and a switcher to move between them. Tauri 2 with a Rust core
(`src-tauri/`) and a TypeScript UI without a framework (`index.html`, `src/`). Its design premises
(tokens, themes, frameless window, the delivery pipeline) come from the owner's Glance project.
`README.md` has the features and how isolation works; `docs/` the designs and process.

## Every change goes through the delivery pipeline

A message that asks for any change to Peripheral (a feature, behaviour, the look or wording, the
build or CI, a bug fix) is a requirement. Run the `deliver` skill before touching product source.
Each stage hands a written document to the next, in `docs/delivery/WI-nnn-title/`:

| # | Stage | Who | Document |
|---|---|---|---|
| 1 | requirements | `product-analyst` | `01-requirements.md` |
| 2 | design | `systems-architect` | `02-design.md` (+ ADRs in `docs/design/`) |
| 3 | security | `security-reviewer` | `03-security-review.md` (+ `docs/security/THREAT-MODEL.md`) |
| 4 | ux | `ux-designer` | `04-ux-review.md` |
| 5 | implement | the main session | the change, its tests, `05-implementation.md` |
| 6 | verify | `check` skill, `code-reviewer`, `security-reviewer`, `ux-designer` | `05-code-review.md`, sign-offs in 03, 04, 05 |
| 7 | release | `release-engineer` | pull request with green CI, `06-release.md` |

`node .claude/pipeline/pipeline.mjs status` says where a work item stands; `advance` moves it on
once its checks pass. Hooks remind you of the open work item on every message and refuse edits to
product source (`src/`, `src-tauri/`, `index.html`, `public/`, `.github/`, package and build
config) until the work item reaches implement. Questions, diagnosis, and changes to `docs/`,
`.claude/`, `CLAUDE.md` and `README.md` need no work item. The process is skipped only when the
owner says so: `node .claude/pipeline/pipeline.mjs bypass "<their words>"` (lapses after 4 hours).

## Rules that hold for every change

- **Branches and pull requests.** `main` changes only through a reviewed pull request with the
  `Checks` and `Build` workflows green. Never push to `main`, tag, publish a release, or touch
  signing keys or repository secrets: the owner does those.
- **Independent review is real or it is reported missing.** A reviewer never reviews its own
  work; if no independent reviewer ran, say so rather than presenting your own reading as one.
- **Tests prove behaviour.** Reproduce a defect first; a fix comes with a test that fails without
  it. Never skip, weaken or delete a failing test to get a pass.
- **One profile's data stays its own.** Each profile runs Claude.exe with its own
  `--user-data-dir` and `CLAUDE_CONFIG_DIR`; nothing copies a login between them, and "copy tools"
  copies `mcpServers` only. Peripheral ends only Claude Desktop processes (matched by executable
  path, never by name alone) of the profile asked for, and deletes only unlinked
  `%APPDATA%\Peripheral-*` folders, re-checked in Rust, after the person confirms.
- **Narrow native surface.** Every Tauri command validates its input in Rust; capabilities in
  `src-tauri/capabilities/` stay as narrow as the feature; nothing runs a shell with input from the
  webview (the profile name reaches PowerShell only through an environment variable).
- **Existing users' data stays readable.** `profiles.json` (with its `version`), data folders and
  their names keep working, or come with an idempotent migration. A renamed profile keeps its
  folder.
- **Claude Desktop can change under us.** Anything Peripheral relies on in Claude (install
  location, `--user-data-dir`, window titles, config file names) is written down in `README.md`
  "How it works", and a change to it is checked on a real install, not assumed.
- **Windows first, and say what was tested.** Peripheral ships for Windows. Windows-only code sits
  behind `cfg(windows)` so the core still builds and tests on Linux. Report what was tested where;
  the browser preview and unit tests are not a real Claude Desktop.
- **The interface** uses CSS custom properties (tokens) only, in System, Light and Dark themes;
  inline SVG icons; nothing loaded from another site; keyboard and touch both work.
- **No personal data in the repository**: no personal paths, emails, account names or folder
  names from the owner's machine in code, docs, tests or fixtures.

## Commands

```sh
npm ci                          # install
npm run typecheck               # TypeScript
npm test                        # interface helper tests (src/model.ts)
npm run test:pipeline           # the pipeline tool's tests
npm run build                   # frontend (tsc + vite) into dist/
cd src-tauri && cargo clippy --all-targets -- -D warnings && cargo test --lib
npm run tauri dev               # run the app
npm run tauri build             # installer for this OS
```

The `check` skill runs the gates in CI's order and covers the browser preview (`src/mock.ts`
answers outside Tauri). CI: `.github/workflows/checks.yml` (fast gates, every pull request) and
`build.yml` (the Windows installer; on a `v*` tag it publishes a release). How this process was adapted and what
CI does and doesn't enforce: `docs/process/operating-model.md`. Open work: `docs/delivery/BACKLOG.md`.
