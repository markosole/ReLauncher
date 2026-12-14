# ReLauncher catalogs and commands

ReLauncher reads `%APPDATA%\ReLauncher\config.json` at startup. Use **Settings → Data** to export a backup or import a catalog for review. Review executable paths, shell presets, commands, shortcuts, hotkeys and startup settings before saving an import. A catalog can launch arbitrary programs under your account. Keep exports private and keep credentials out of configuration files.

## Create your first action

Open the panel and select **Settings → Actions → New action**. Enter a name, choose a **Type** and a **Section**, then fill the fields below. The examples assume the default **Tools** section and shells. Replace example directories with existing folders you control. Keep **Enabled** on and administrator access off. Choose **Done** and **Save changes**. Search by name and press Enter.

| Name | Type | Fields |
| --- | --- | --- |
| Notes | Application | **Application** `notepad.exe`. To open an existing file, add **Arguments** `"C:\Examples\Project notes.txt"` |
| Show files | Shell command | **Shell** Command Prompt, **Working directory** `%TEMP%`, **Command** `dir /b` |
| Hello | Shell command | **Shell** Command Prompt, **Working directory** `C:\Examples\Demo Tools`, **Command** `call "hello.bat" "Project Atlas"` |
| List scripts | Shell command | **Shell** Windows PowerShell, **Working directory** `C:\Examples\Demo Tools`, **Command** `Get-ChildItem -File` |
| Start server | Shell command | **Shell** Command Prompt, **Working directory** `C:\Examples\Demo Site`, **Command** `node server.js` |
| Start npm | Shell command | **Shell** Command Prompt, **Working directory** the folder containing `package.json`, **Command** `npm run dev` |

For **Hello**, save this as `hello.bat` in the working directory. In Notepad choose **All files** to avoid a hidden `.txt` extension. Running the action prints `Hello, Project Atlas!` in a window that stays open.

```bat
@echo off
echo Hello, %~1!
```

For **Start server**, install Node.js and verify `node --version` in a fresh Command Prompt. Restart ReLauncher after changes to PATH. Save the following as `server.js` in the working directory. Launch it, open `http://127.0.0.1:3000/` in a browser and press Ctrl+C in the terminal to stop it.

```js
const http = require("node:http");
http.createServer((request, response) => {
  response.end("Hello from ReLauncher!");
}).listen(3000, "127.0.0.1");
```

For **Start npm**, use a trusted project with its dependencies installed and a `dev` script. For the server above, save `{"scripts":{"dev":"node server.js"}}` as `package.json` beside `server.js`. Stop the first server before starting another on the same port. Test the command manually in that directory if it fails.

To skip checking for new versions on startup, open **Help & updates**, turn off **Check for updates at startup**, and save changes. The JSON preference is `"check_for_updates": false`. Older catalogs default to checks enabled when first opened in 1.1.0.

## Edit the catalog

Quit ReLauncher before hand-editing the live file. Use UTF-8 JSON, up to 4 MiB. Saving validates the catalog and replaces the file through a temporary file in the same folder. Reading an invalid file leaves its contents intact. Make a separate backup before saving changes from a fallback configuration.

The following complete version 1 catalog opens an interactive CMD window or starts Notepad. Neither example requires administrator access.

```json
{
  "schema_version": 1,
  "sections": ["Tools"],
  "shells": [
    {
      "id": "cmd",
      "name": "Command Prompt",
      "program": "cmd.exe",
      "args": ["/D", "/K", "{command}"]
    }
  ],
  "actions": [
    {
      "id": "terminal",
      "section": "Tools",
      "name": "Command Prompt",
      "type": "shell",
      "shell": "cmd",
      "working_directory": "%TEMP%",
      "tags": ["terminal", "cmd"],
      "pinned": true
    },
    {
      "id": "editor",
      "section": "Tools",
      "name": "Notepad",
      "type": "exe",
      "target": "notepad.exe",
      "close_panel_after_run": true
    }
  ]
}
```

Keep at least one section and a shell with ID `cmd`. Action IDs, shell IDs, shell names and section names must each be unique within their group, ignoring case. Use the exact spelling of the referenced section name and shell ID. Action order follows the array within each section. Refer to an export for all appearance and access preferences. Last-run history is stored separately.

| JSON type | Target | Other fields |
|---|---|---|
| `shell` | Optional command text | `shell` selects a preset, default `cmd` |
| `exe` | Program name or full executable path | Optional `args` array |
| `shortcut` | Full path to a Windows `.lnk` | Windows resolves the link. Optional `args` are passed to the handler |
| `file` | Full file path | Uses the default association |
| `folder` | Full folder path | Opens in the Windows shell |
| `uri` | Registered URI such as `ms-settings:` | Encode spaces as `%20` |
| `open_with` | Full file path | Set `program` to an executable. The file follows any `args` |

Optional fields include `icon`, `tags`, `pinned`, `hotkey`, `enabled`, `working_directory`, `confirm`, `run_as_admin` and `close_panel_after_run`. Omit the close override or set it to `null` to inherit `close_panel_after_action`, which defaults to false. Disabled actions remain editable. A custom icon can use a local PNG, JPEG or ICO image.

## Paths, arguments and shell text

- Use absolute paths without enclosing quotes in file, folder, executable and working directory fields. Windows variables such as `%TEMP%` expand in paths. In JSON use `\\` for one literal backslash. Validation permits a disconnected drive or missing program. Launch reports unavailable targets.
- For a bare program name, ReLauncher tries Windows system directories, absolute directories in PATH and Windows App Paths registrations. Use an explicit full path for predictable behavior. Administrator actions skip PATH and per-user App Paths. Use the shell action type for scripts.
- In the arguments editor, double-quote a value containing whitespace. For example, `--label "Project Atlas" ""` becomes `["--label", "Project Atlas", ""]` in JSON. Escape a literal quote with a backslash. Double trailing backslashes before the closing quote. Windows programs can interpret their argument strings differently.
- The optional `env` field on a shell, executable or Open With action accepts a JSON object of string values, for example `{"MODE":"demo"}`. It applies to the child process. ReLauncher resolves the program and working directory before applying that overlay.
- Put `{command}` in its own argument in a shell preset. The command field contains actual shell text, including any shell-specific quoting or operators. When the command is blank, a template containing this placeholder is omitted. A fixed template without a placeholder always applies and requires a blank command.
- **Copy command** previews the resolved program or Windows association target and arguments without launching it. The preview omits the working directory, environment and elevation state. Treat it as sensitive text. Review shell operators and quoting before pasting into any terminal.

| Preset | Program | Argument template in Settings |
|---|---|---|
| Keep CMD open | `cmd.exe` | `/D /K {command}` |
| Exit CMD after command | `cmd.exe` | `/D /C {command}` |
| Windows PowerShell | `powershell.exe` | `-NoExit -Command {command}` |
| PowerShell script | `pwsh.exe` | `-File {command}` with the script path in the command field |
| Windows Terminal profile | `wt.exe` | `-p "Command Prompt"` with a blank command |

For CMD, ReLauncher supplies `/D` to disable AutoRun and uses `/S` plus outer double quotes around a nonempty command. The placeholder must follow `/C` or `/K` at the end of the template. Other shells receive the command as one argument.

A successful launch means Windows accepted the request. When Windows returns a process handle, ReLauncher watches for a nonzero exit code while still running. A reused application may have no new process. Interactive shells can stay open after command failures. Closing a console with Ctrl+C may end the process without a failure message.

## Administrator access

Start ReLauncher as a normal user. **Confirm before running administrator actions** defaults to on. Individual actions can always request confirmation. Enabling administrator access on a shell affects every action that uses it. Administrator mode is available for shells, applications, Open With and shortcuts. Choose a trusted executable and directory for privileged work.

On the first administrator request Windows prompts for permission to start a separate helper. This requires elevation of the same Windows account in the same Windows session. Approving with a different administrator account is unsupported. The main UI retains its original privileges.

The launcher creates a single local named pipe. Both ends verify live process IDs. The helper also checks elevation, the launcher executable path, Windows account and session. The helper accepts one snapshot of enabled administrator actions and subsequently accepts only IDs from that snapshot. Saving Settings, quitting or selecting **Settings → Safety → Revoke session** ends reuse. Revocation leaves programs already started running.

While the session is active, later administrator actions can run without another UAC prompt. Keep confirmations enabled. A trusted catalog does not freeze files on disk. A changed program, script, shortcut or working directory can change what runs. This design assumes a trusted launcher process and cannot protect against code already controlling that process or its account. Revoke the session when finished.

## Verification

Run `cargo test --locked` from the application repository. The command and catalog tests use temporary directories, synthetic process fixtures and a local test pipe. They check argument quoting, schema errors, atomic replacement, process failure reporting, peer identity, rejected IDs and disconnect handling without requesting elevation.

For manual verification in a disposable Windows session, use two harmless administrator actions. Check cancellation first, approve one request, confirm the second reuses the session, then revoke and check that Windows asks again. Quit ReLauncher and verify the helper exits. These checks require interactive Windows consent.
