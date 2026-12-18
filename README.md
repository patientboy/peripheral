# Peripheral

**Several Claude Desktop logins, side by side.** Peripheral gives each of your Claude accounts
(work, personal, a client) its own profile: its own login, history, settings and MCP servers,
running in its own window at the same time as the others. Switch between them from the tray, a
global shortcut, or a quick switcher.

Windows 10 and 11. Free and open source.

## Features

- **Profiles.** A name, one of 8 icons and 6 colours. Unlimited profiles, all able to run at once.
  The **Default** profile is Claude as installed, with your usual data.
- **Open, Focus, Restart, Stop** for each profile. Stop leaves its data as it is.
- **Window titles** say which profile they are ("Claude - Work"), and each profile can remember
  its window's position and size.
- **Shortcuts.** Give any profile a global shortcut that focuses it, or opens it if it isn't
  running. **Ctrl+`** (configurable) opens a switcher: type to filter, arrows to move, Enter to
  switch, Esc to close.
- **Tray.** Closing the window keeps Peripheral in the tray; the tray menu opens or focuses any
  profile, and its tooltip says how many run.
- **Start with Windows**, and per profile: open when Peripheral starts, and reopen if it closes
  without Peripheral stopping it (up to 3 times in 10 minutes).
- **MCP servers per profile**, edited in the app with checks before saving (the previous file is
  kept as `.bak`). A new profile can copy another profile's MCP servers, never its login.
- **Claude Code per profile.** Each profile has its own `CLAUDE_CONFIG_DIR`, and "Open Claude Code
  terminal" opens PowerShell set up for it, so `claude` signs in and keeps settings per profile.
- **Picks up what's already running.** Instances are found by their command line, so windows
  opened before Peripheral started, or after it restarted, are still recognised. A Claude
  instance running from a folder no profile has can be added as a profile.
- **Data folders.** Disk use per profile, Open folder, and deleted profiles' folders kept so they
  can be reattached later or deleted for good.
- **Resource warning** when more than 4 (configurable) profiles run. It only warns.
- **Export and import** profile settings as JSON. Exports never contain logins or conversations.
- **Light, dark or system theme**, a frameless window, keyboard throughout.

## How it works

Claude Desktop is an Electron app. Peripheral starts `Claude.exe` for each profile with
`--user-data-dir=%APPDATA%\Peripheral-<name>`. Chromium keys its one-copy-at-a-time lock on that
folder, so each profile runs as a separate instance with its own login. Claude Code gets
`CLAUDE_CONFIG_DIR=%USERPROFILE%\.claude-<name>`. The data folder sits directly in `%APPDATA%`
because, as reported by people who run Claude this way, Claude's Cowork VM looks for its files
under `%APPDATA%\<folder>`.

Peripheral finds Claude.exe by itself: the Microsoft Store (MSIX) install via `Get-AppxPackage`,
or the older per-user install in `%LOCALAPPDATA%\AnthropicClaude`. You can also choose Claude.exe
in Settings.

These are not documented Anthropic interfaces, and a Claude update can change them. Known limits,
as reported by others running Claude this way (not yet confirmed here):

- Signing in uses a `claude://` link that goes to whichever instance is open, so sign in to a new
  profile while the others are closed, or one at a time.
- Only one profile at a time can run Cowork's VM.
- Claude's own updater restarts only the instance it updates; restart other profiles after an
  update.
- If Windows refuses to start Claude.exe from its install folder, copy the app folder elsewhere
  and choose that Claude.exe in Settings.

## Downloads

Installers are built by the `Build` workflow. Until the first release, download
`Peripheral-Windows` from the latest successful run on the Actions tab. The installer isn't
code-signed, so Windows SmartScreen may warn: **More info → Run anyway**.

## Building

```sh
npm ci
npm run tauri dev      # run it
npm run tauri build    # installer
```

Needs Node 22 and Rust stable (on Windows, with the WebView2 runtime that Windows 10/11 ships).
`CLAUDE.md` has the rules and checks for changes; `docs/` the design and process.
