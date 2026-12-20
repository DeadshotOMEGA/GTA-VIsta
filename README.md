# GTA VIsta

GTA VIsta is an independent Windows mod manager based on [aVIary](https://github.com/CrumbleCode/aVIary). The first preview runs on Windows x64. Its installer is for local testing and automatic application updates are disabled.

![GTA VIsta Discover in the dark theme](docs/discover.png)

## Getting started

Discover opens without a game. The [official registry](https://github.com/DeadshotOMEGA/GTA-VIsta-registry) starts with seven build definitions and zero listed mods. Add an optional registry or GitHub repository from **Add Source** to browse additional content. Check the author and source before installing externally supplied mods.

Use **Add Game** to choose a supported build. If you use aVIary too, keep the game and mods directories separate. GTA VIsta reads the default aVIary configuration to detect conflicts. It cannot discover custom portable profiles. No settings or mod ownership are migrated. GTA VIsta keeps its own state in `%LOCALAPPDATA%\GTAVista`.

- **My Mods** manages installed versions, dependencies, toggles, rollback, manual files and removal.
- **Mod Lists** saves and shares sets of enabled mods. A `GTAVISTA-LIST:` code or `gtavista://list/` link opens a preview. Legacy aVIary imports are rejected because the catalogs have independent IDs.
- **Settings** manages builds, sources, language, theme and storage. Americas Launcher integration reads its settings only.

GTA VIsta verifies the official index against its embedded Ed25519 public key before caching it and checks downloaded mod files against their expected SHA-256 hashes. A catalog signature identifies its publisher. Check the source and compatibility of mods before installing them.

## Build on Windows

Use stable Rust with the x64 MSVC target, Visual Studio C++ build tools, WebView2 and Node.js LTS with npm. Run these commands in PowerShell from the repository root.

```powershell
Set-Location app
npm.cmd ci
npm.cmd run lint
npm.cmd test
npm.cmd run build
Set-Location ..
cargo fmt --all --check
cargo clippy --workspace --all-targets --locked -- -D warnings
cargo test --workspace --locked
```

For a disposable development session, create a new directory of fake builds and a signed sample catalog. The generator refuses existing directories. Use the printed variables together in the development shell only.

```powershell
$demo = Join-Path $env:TEMP ("gtavista-demo-" + [guid]::NewGuid().ToString("N"))
cargo run --locked -p aviary-core --example demo_world -- $demo
# Set GTAVISTA_HOME, GTAVISTA_LOCALAPPDATA and GTAVISTA_OFFICIAL_KEY to the printed values.
Set-Location app
npm.cmd run tauri -- dev
```

To build a local installer and matching SHA-256 checksum, run `npm.cmd run package:windows` from `app` after `npm.cmd ci`. The files are written to `dist/` at the repository root. The installer uses the current Windows account and is unsigned. Release builds always use the embedded verification key. The catalog signing key is separate from application signing and is never needed to build the app.

Run `node scripts/notices.mjs` from the root after dependency changes. Review upstream changes on a separate branch before merging. Preserve local storage, signing, update and protocol settings when integrating upstream fixes.

## Credits

Based on [CrumbleCode/aVIary v0.1.9](https://github.com/CrumbleCode/aVIary/tree/663fe343a5d482c2594e2d818fec9162c1e16b68), copyright (c) 2026 CrumbleCode, under the [MIT license](LICENSE). See [third-party notices](THIRD-PARTY-NOTICES.txt) for dependencies. Individual mods retain their authors' licenses.

Independent community project with no affiliation to Rockstar Games or Take-Two Interactive. Contains no game files. Retail GTA VI compatibility has not been verified.
