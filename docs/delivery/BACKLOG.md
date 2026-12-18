# Backlog

Open work, one line each. A work item picks one up through the `deliver` skill.

| Id | What | Why |
|---|---|---|
| QA-01 | Prove the core on a real Windows machine: MSIX and per-user installs, launch with `--user-data-dir`, window title and focus, stop, reattach after restarting Peripheral | Unit tests and the preview can't, and Claude Desktop's behaviour isn't documented |
| FEA-01 | Attention badge when a background profile's window flashes for attention | In the reference app; needs a window hook |
| FEA-02 | Sessions board for Claude Code (Working, Needs you, Done, Stalled) and completion notifications | In the reference app; needs Claude Code hooks per profile |
| FEA-03 | QuickPrompt (text sent to Claude on launch) and QuickAsk (one question to several profiles) | In the reference app; needs typing into Claude's window, a security review first |
| FEA-04 | Do Not Disturb | Pairs with FEA-01 and FEA-02 |
| FEA-05 | Claude Code MCP servers per profile ("copy from default") | Desktop MCP servers are done; Claude Code keeps its own |
| FEA-06 | Interface languages (French, Spanish, German) | In the reference app |
| REL-01 | Code-sign the installer and add the in-app updater (as Glance does) | SmartScreen warns on an unsigned installer |
| UX-01 | Drag to reorder profiles (Move up / Move down exist) | Faster with many profiles |
