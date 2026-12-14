<p align="center">
  <img src="assets/relauncher.svg" width="72" alt="ReLauncher logo">
</p>

<h1 align="center">ReLauncher</h1>

<p align="center">
  <strong>Open apps, find files, and run commands.</strong><br>
  A native Windows launcher that remembers the arguments, shell, and working folder for each action.
</p>

<p align="center">
  <a href="https://relauncher.reflect.ba/"><strong>Website</strong></a>
  &nbsp;&middot;&nbsp;
  <a href="https://relauncher.reflect.ba/downloads/ReLauncher_1.1.0_x64-setup.exe"><strong>Download for Windows</strong></a>
  &nbsp;&middot;&nbsp;
  <a href="#development"><strong>Development</strong></a>
</p>

<p align="center">
  Windows 10/11 x64 &nbsp;&bull;&nbsp; Installer or standalone EXE &nbsp;&bull;&nbsp; Works offline
</p>

## From shortcut to launch

Press `Ctrl+Alt+Space`, click the floating orb, or double-click the tray icon. Type `calc` to find Calculator or `math` to find it by tag. Use ↑ and ↓ to choose a result, Enter to run it, and Esc to hide the panel.

Open **Settings → Actions → New action**. Choose **Application** and enter `notepad.exe`, or choose **Shell command** and run `npm run dev` in the folder that contains your project's `package.json`. Choose **Done** to update the draft, then **Save changes** to apply it.

Use `Ctrl+Shift+C` to copy the selected command for review. The [illustrated guides](https://relauncher.reflect.ba/guides/) walk through applications, batch files, PowerShell, and Node.js. See [ACTIONS.md](ACTIONS.md) for local examples, shell templates, and JSON fields.

## Highlights

- ✓ **Find an action by name or tag.** Group related actions into sections, pin favorites, and assign direct hotkeys.
- ✓ **Open seven kinds of targets.** Start an application, follow a shortcut, open a file or folder, visit a URI, pick a specific program for a file, or run a shell command.
- ✓ **Start a project in its own folder.** Save arguments and environment variables for an individual action. Define reusable shell presets.
- ✓ **Review sensitive actions.** Ask for confirmation before a launch and revoke an administrator session from Settings.
- ✓ **Choose where the panel appears.** Pick a monitor, use a dark or light theme, and adjust the floating orb.
- ✓ **Keep a backup.** Export a JSON catalog, review an import as a draft, and save it when ready.

### Size, memory, and performance

| ReLauncher metric | Result |
| --- | --- |
| Default catalog | **9 actions** across two sections, with two shell presets |
| Catalog size limit | **4 MiB** of UTF-8 JSON |
| Update check | **8 KiB** maximum response, read on a background thread |
| Idle operation | The tray process stays resident. The hidden panel reopens in the same process. |

## Local by default

Settings and commands live in `%APPDATA%\ReLauncher`. The orb position and last action are separate from `config.json`. No account is required. Commands you configure can access the network. Keep exports private and leave credentials out of commands and environment values.

On startup, ReLauncher requests [version.json](https://relauncher.reflect.ba/version/version.json) over HTTPS. The request sends no catalog, action history, or device identifier. The server sees ordinary connection information such as the IP address. Disable startup checks or check manually in **Settings → Help & updates**. A newer release offers a browser download. Installation requires your approval.

## Install

**[Download the ReLauncher 1.1.0 installer](https://relauncher.reflect.ba/downloads/ReLauncher_1.1.0_x64-setup.exe)** for **Windows 10 or Windows 11 (x64)**.

1. Run setup for your Windows account, or save the [standalone executable](https://relauncher.reflect.ba/downloads/ReLauncher.exe) in a permanent folder. [SHA-256 checksums](https://relauncher.reflect.ba/downloads/SHA256SUMS.txt) are available for both.
2. Launch ReLauncher and press `Ctrl+,` to open Settings. If another app owns the shortcut, use the tray icon and change **Access → Show the panel**.
3. Before upgrading, export your catalog under **Data** and select **Quit** in the tray. To uninstall, first disable **Start with Windows**, save, and quit. Remove the installed app in Windows Settings or delete the standalone EXE. Your catalog stays in your profile.

## How it works

```text
Global hotkey / orb / tray → Rune search panel → Selected action
Direct action hotkey ────────────────────────────┘
                                                  ├─ Application or shell → Child process
                                                  ├─ File, folder, shortcut or URI → Windows shell
                                                  └─ Administrator action → UAC helper
```

Administrator actions can reuse approval in the current session. Saving Settings, quitting, or choosing **Safety → Revoke session** ends reuse. Review the [administrator access model](ACTIONS.md#administrator-access) before enabling it.

## Development

The [repository](https://github.com/markosole/ReLauncher) contains the Windows app, tests, and installer source. [Rune](https://github.com/anomalyco/rune/tree/87001aa9598e6541c1ab07b3664eb89cc00e90cd) is pinned in `Cargo.toml` with matching workspace overrides. The unused `sctk-adwaita` patch warning is expected on Windows.

### Prerequisites

- Windows x64, Git, Rustup with the MSVC toolchain in `rust-toolchain.toml`, Visual Studio C++ Build Tools, and a Windows SDK.
- Python 3.12 for tests and release checks. The first build fetches locked dependencies.
- For packaging, install Gitleaks 8.30.1 and Inno Setup 6 with `x64compatible` support. Set `ISCC` to the full compiler path if installed outside its default location and PATH.

### Run locally

```bat
git clone https://github.com/markosole/ReLauncher.git
cd ReLauncher
run-dev.bat --sandbox
```

Add `--settings` for a separate Settings preview or `--light` for light mode. Sandbox previews use synthetic actions and simulate launches. Run `run-dev.bat` without flags for the resident app after quitting other instances.

### Quality checks

```bat
test.bat
```

The suite runs formatting, Clippy, locked tests, a binary smoke check, and four headless Rune render scenarios. Tests use temporary data, local Windows resources, and short-lived child processes. For OS isolation, run `scripts\windows-sandbox.ps1` after building on a PC with Windows Sandbox enabled. See [Contributing](CONTRIBUTING.md) for the review checklist.

### Build the standalone release and installer

Create a private file with one local identifier per line in ignored `.qa/terms.local` or point `RELAUNCHER_TERMS` to an external file. Include private project names, account names, and internal domains. Start from a reviewed, clean commit.

```bat
run-release.bat
```

The wrapper checks reachable Git history and source, runs the test suite, remaps build paths, scans the binaries, and verifies the extracted installer payload. Review `releases/1.1.0-clean/` for both executables, checksums, notices, and the update manifest. Use `--run` to open the verified standalone build. Signing and publication are separate steps.

## Tech stack

- **Rust and Rune** for the native interface, rendering, and keyboard navigation.
- **Win32 and WinHTTP** for desktop integration, launching, and HTTPS version checks.
- **Serde and JSON** for the catalog. **Inno Setup** for per-user installation.

## Current scope

ReLauncher targets Windows x64. Shell actions use programs already installed on the PC. A successful launch means Windows accepted the request. Check the console for the result of a command. Administrator approvals require the same Windows account and session.

---

<p align="center">
  Built by <a href="https://reflect.ba/">Reflect DEV</a>.
</p>
