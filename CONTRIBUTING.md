# Contributing to ReLauncher

Start with the [development setup](README.md#development). Use a topic branch and keep unrelated changes in separate pull requests.

## Find the right module

| Area | Source |
| --- | --- |
| Catalog defaults, validation, paths, argument parsing | `src/model.rs` |
| Search, keyboard navigation, status messages | `src/main.rs` and `src/panel.rs` |
| Action editor, preferences, draft and save flow | `src/settings.rs` and `src/settings/` |
| Hotkeys, tray, startup, orb and monitors | `src/desktop.rs` and `src/desktop/` |
| Process creation, command preview, administrator helper | `src/launch.rs` and `src/launch/` |
| Version comparisons, manifest validation, HTTPS | `src/updates.rs` |
| Test and release gates | `scripts/` and `installer/` |

## Before submitting

- [ ] Reproduce the issue with a synthetic catalog in `run-dev.bat --sandbox`. This is a preview. Use an isolated Windows account or VM for real launches and administrator tests.
- [ ] Include a regression test. Keep network, private profiles, live services, and elevation out of automated tests.
- [ ] Run `test.bat` on Windows and report the results. For visual changes check both themes, keyboard behavior, and the smallest Settings window.
- [ ] Preserve earlier catalogs with Serde defaults. Update [the action reference](ACTIONS.md) when fields or behavior change.
- [ ] Check `git diff --cached --check` and inspect every staged file. Exclude local paths, private commands, exports, tokens, logs, build outputs, and personal screenshots.
- [ ] Describe the user-visible change, how to test it, and any remaining limitations. Use synthetic data for examples and screenshots.

For security issues, avoid public reports containing sensitive details. Use a private reporting channel agreed with the maintainer. Never include a real credential in a reproduction.

## Maintainer notes

Use the [release wrapper](README.md#build-the-standalone-release-and-installer) for distribution builds. Bump the package version and lockfile together. Stable update manifests use numeric `major.minor.patch` and the exact path `/downloads/ReLauncher_<version>_x64-setup.exe`. Host the verified installer first and replace `/version/version.json` last. Confirm downloaded hashes after deployment. Keep generated files outside Git.
