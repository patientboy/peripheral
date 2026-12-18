---
name: check
description: Runs Peripheral's local quality gates (TypeScript type-check and build, pipeline tool tests, Rust lint and tests) and the browser preview, the same checks CI runs on a pull request, and reports each result plainly. Use before committing, at the end of a work item's verify stage, when the owner asks whether the project is healthy, or to reproduce a CI failure.
---

# Checking Peripheral

The same gates as the `Checks` workflow (`.github/workflows/checks.yml`), run here so a pull request
goes up green. Run them from the repository root; read every output to the end.

| # | Gate | Command | Takes |
|---|---|---|---|
| 1 | TypeScript | `npm run typecheck` | ~10 s |
| 2 | Pipeline tool | `npm run test:pipeline` | ~1 s |
| 2a | Interface helpers | `npm test` | ~1 s |
| 3 | Rust lint | `cargo clippy --all-targets` (in `src-tauri`) | 1-3 min |
| 4 | Rust tests | `cargo test --lib` (in `src-tauri`) | 1-3 min |
| 5 | Frontend build | `npm run build` | ~10 s |

On Windows, cargo is at `%USERPROFILE%\.cargo\bin\cargo.exe` if it isn't on the PATH.

Rules:
- Clippy must report no errors or warnings.
- A new colour is a token in both theme blocks of `src/style.css`, never a literal in a component.
- A failing test is a defect in the change. Report the test, the assertion and what it means;
  never skip, weaken or delete it to get a pass.
- Peripheral ships for Windows. The Rust core also compiles and tests on Linux (the Windows-only
  parts are behind `cfg(windows)`), so say which platform a result covers.

## The browser preview (anything a person sees)

1. `npx vite --port 1431 --strictPort` in the background.
2. Open `http://localhost:1431/` (and `/?view=switcher`) with the browser preview tools. Outside
   Tauri, `src/api.ts` answers from `src/mock.ts`: sample profiles, nothing started.
3. Walk the flow; check Dark and Light, 375 px, keyboard only, and the console.
4. Stop the server by the process listening on port 1431 when done.

A preview proves the UI's logic and look with mocked answers. It doesn't prove the native side or
real Claude Desktop instances: say so when reporting.

## Reporting

One line per gate: passed / failed (with the first failing line) / not run (why). Then what the
results cover and what they don't (platforms, real machines).
