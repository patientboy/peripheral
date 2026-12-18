# Threat model

What Peripheral protects, from whom, and where the checks are. Kept current by the
`security-reviewer` agent.

## Assets

- Each profile's Claude login, conversations and settings, in its data folder
  (`%APPDATA%\Peripheral-*`, or `%APPDATA%\Claude` for the default profile).
- Each profile's MCP config (`claude_desktop_config.json`): it names programs Claude runs, and its
  `env` values can hold secrets.
- Each profile's Claude Code config (`CLAUDE_CONFIG_DIR`).

## Boundaries and controls

| Boundary | Risk | Control |
|---|---|---|
| Webview → Rust commands | A bug or injected script in the UI asks for something harmful | Every command validates in Rust; capabilities list only window controls and file dialogs; CSP allows nothing from another site |
| Rust → processes | Ending the wrong program | Only processes whose executable is Claude Desktop (WindowsApps `Claude_*`, `AnthropicClaude`, or the chosen path), grouped by `--user-data-dir` (`claude.rs`, tested) |
| Rust → PowerShell | Command injection | Fixed command lines; the profile name only through an environment variable |
| Rust → files (delete) | Deleting the wrong folder | Only unlinked folders named `Peripheral-*` directly in `%APPDATA%`, real folders (no links or junctions), re-listed in Rust at the moment of deleting, refused while Claude runs from it, after a confirmation |
| Rust → MCP config | A broken or unexpected config | JSON and server shape checked before writing; the previous file kept as `.bak`; copying between profiles takes `mcpServers` only |
| Import file | A crafted export | Size-capped, names validated, data folders kept only if they're Peripheral's own and unowned, otherwise new ones |
| Logs | Leaking secrets | `diagnostics.log` holds versions, paths, profile ids and results only, never config contents |

## Not in scope

Another program running as the same Windows user can read every profile's files; Peripheral adds
no protection there, and neither does Claude Desktop's own data folder.
