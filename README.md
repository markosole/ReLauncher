# ReLauncher

A local action launcher for x64 Windows. Press **Ctrl+Alt+Space**, double-click the tray icon or click the floating orb. Type part of a name or tag, choose an action with ↑ and ↓ and press Enter. Escape hides the panel. The tray menu can pause hotkeys or quit completely.

Open Settings with **Ctrl+,** or the panel footer. Save the draft to apply your edits. To copy the selected command without launching it, use **Ctrl+Shift+C**. Read [ACTIONS.md](ACTIONS.md) before importing commands or enabling administrator access.

## Local development

Use the MSVC Rust toolchain from rust-toolchain.toml with Visual Studio C++ Build Tools, a Windows SDK and Git. The first run downloads pinned dependencies. Python 3.12 is used for testing and releases.

- `run-dev.bat` builds and launches the resident app. Quit an existing instance through the tray to switch builds.
- `run-dev.bat --sandbox` opens a preview with an in-memory catalog and simulated launches. Add `--settings` for the separate Settings preview or `--light` for light mode.
- `test.bat` runs formatting, Clippy, locked tests, a binary smoke test and four Rune render checks. It uses synthetic data and temporary files. This is application-level isolation. Some integration tests use hidden Win32 windows, a non-elevated local pipe and a short-lived child process.
- `scripts\windows-sandbox.ps1` prepares a disposable Windows Sandbox session for the verified executable. Run it on a Windows edition with that feature enabled.

ReLauncher stores settings under `%APPDATA%\ReLauncher`. Orb positions and last-run state stay separate from the catalog. If a hand edit breaks the catalog, the panel opens with defaults and a warning. Back up the invalid file before saving. To remove the app, first disable start with Windows, then quit via the tray. Keep your catalog if you want to reuse it.

## Local release

Install Gitleaks 8.30.1 or compatible and supply a private list of local identifiers, one per line in ignored `.qa/terms.local` or via the file path in `RELAUNCHER_TERMS`. Include private client and project names, account names, and internal domains. Keep the list outside source control.

Use **run-release.bat** from a reviewed, clean local commit. Add `--run` to launch after verification. The wrapper verifies history and a clean source snapshot, runs the test suite, remaps build paths and checks the executable and exact staged copy before recording SHA-256. The only output intended for review is `releases/1.0.0-clean/`. No publishing, code signing or installer is included. Complete third-party license review, interactive UAC and hardware checks before public distribution.

Rune is pinned to one Git revision with its matching workspace overrides. The unused sctk-adwaita patch warning is expected on this Windows-only build.
