# GTA VIsta Preview 23 implementation plan

**Version** `0.1.0-preview.23` · **Status** Implemented locally for Windows x64. See the [user guide](preview-23.md) and `target/preview-23/verification.md` for results and limits.

[Roadmap §7](previews-21-23-plan.md#7) · [Applications storage §8](previews-21-23-plan.md#8) · [Loader diagnostics §10C](previews-21-23-plan.md#logs-23) · [Acceptance checks](previews-21-23-plan.md#check-23) · [Preview 22 guide](preview-22.md)

A player should be able to answer three questions in the project drawer. **Which app will VIsta launch? Which plugins are installed for this game? What actually started last time?** Each answer needs its own evidence. For example, LootGoblin can be up to date while its ASI needs attention and its last launch still shows a conflict.

## Step 0 — Set the Codex Goal

The implementation Goal was set before code changes, using this plan, the roadmap and the Preview 22 verification notes.

> Deliver GTA VIsta 0.1.0-preview.23 locally for Windows x64. Implement §7 and §10C using §8 Applications storage. Let players link, prepare, launch, update and roll back portable apps, compare their game plugins independently, review recurring conflicts and distinguish current files from verified loader starts. Preserve Preview 21 and 22 workflows, profiles, links, history, sources, artwork, staging and safety checks. Pass the isolated acceptance matrix and release checks below. Produce the executable, installer, portable ZIP, resources, checksums, screenshots and verification notes under target/preview-23 and a user guide in docs. Never install or publish the preview, run a real third-party installer or test against a live game, launcher, app or profile. Stop after Preview 23.

The local handoff records the numbered acceptance checks, skipped tests, limitations and artifact paths. It also covers the correction to Mod Library author sorting for optional PortWatch data.

## Decisions and boundaries

| Decision | Player experience |
| --- | --- |
| Controls live in the **project drawer** | **Installations** shows status and shortcuts to the same controls, including for apps with no game files. Keep the existing sidebar and compact Mod Library cards. |
| Assisted updates use a **separate copy** | Review personal data, switch the active copy explicitly and keep the previous folder available for rollback. Existing linked folders stay in place. |
| **Start alongside game** is opt-in per game | Start only after VIsta successfully submits a normal **Play** request. Skip **Open Launcher**, **Play without mods**, safe mode, failed requests, external launches and VIsta startup. |

Preserve the manual manager model. No automatic game file deployment, migration, deletion, background updater, process termination or launcher reconfiguration. Keep Mod Lists hidden. Keep PortWatch optional and separate from local evidence, signed framework rules and repository identity.

## 1. Establish the baseline and separate the records

Start with isolated fixtures for a Preview 22 profile, two VODKA runner paths, a portable folder, staged releases and synthetic loader logs. Record the existing file hashes and associations. Use the same fixtures throughout the work.

| Existing behavior | Implementation change |
| --- | --- |
| [Storage](../crates/core/src/packages.rs) already separates Downloads, Staging and Applications. [Locations](../crates/core/src/locations.rs) protect game, launcher and save paths. | Reuse the configured Applications root. Add validation for permanent app subfolders and externally linked copies. Changing a storage preference affects future copies only. |
| [Stage inspection](../crates/core/src/packages/inspection.rs) treats generic EXEs as installer candidates and skips runtime trees. | Separate suggestions from the complete list of files to copy. Keep lightweight inspection for ordinary packages. |
| [Project links](../crates/core/src/manage.rs), [installation history](../crates/core/src/installation.rs) and [inventory](../crates/core/src/inventory.rs) describe game files. | Add an app registry in VIsta's private profile and join it to game evidence by canonical project and installation ID. Keep app originals outside active mod counts. |
| [Framework scans](../crates/core/src/frameworks.rs) feed [useGameScan](../app/src/hooks/data.ts). | Extend this snapshot with plugin comparisons and launch findings. Read the shared app list independently so it remains available without a selected game. |

Add a Rust `applications` module with a versioned, atomically written local store. Use existing repository aliases so GitHub and GTA Hub links resolve consistently. Use stable IDs independent of display names, versions, paths and mutable release URLs.

- **App record** — ID, canonical project, selected type, update owner, active copy ID and prior copy references. One update owner per app across games. Require an explicit choice if multiple copies could belong to one project.
- **Copy record** — linked or VIsta-prepared origin, absolute root, relative EXE and working directory, confirmed executable digest, optional receipt ID, observed version with evidence and optional manual correction. Keep the original observation. Flag a correction for review when its underlying copy changes.
- **Game association** — app ID plus `Install.id`, opt-in launch flag and references to approved project links. Resolve current plugin paths, hashes, versions and dependencies from that game's scan. Reusing an app for a relocated runner requires a new association. Never inherit the old game's plugin state or launch opt-in.
- **Live observations** — presence, running state, current bundle matches and scan errors. Refresh on demand. A saved PID, staged receipt or prior scan cannot establish what is running now.
- **Review data** — keep pending copy operations, previous launch summaries and conflict decisions separate from user-approved installation history. Bound retention and store only structured evidence.

Missing records default to an empty registry with automatic start off. Preserve unreadable or newer records and offer a read-only error state. Unlinking removes only the selected association after review. Explain any remaining users of a shared app. Never delete the folder or rewrite game history.

**Exit check** — open a Preview 22 fixture with no app records, link one app to two synthetic runners and switch between them. Confirm independent plugin status and launch preferences without modifying existing links or history.

## 2. Identify a portable app and confirm its location

Add a project-level installation type selector to the existing guide. Offer **Automatic detection**, **Manual file copy**, **EXE installer**, **Batch/CMD installer**, **PowerShell installer**, **Portable application** and **Portable application with game plugins**. Preserve existing MSI, MSIX, archive and script handling wherever supported. Keep the selected type distinct from the recorded method of an earlier installation.

Use package layout, plausible launcher EXEs, installer names, companion payloads and known project evidence for suggestions. Exclude helpers, uninstallers and bundled runtimes from launcher suggestions. Require a choice for multiple programs, mixed scripts or uncertain layouts. Let players correct or reset suggestions. Never execute code during inspection.

1. **Link existing folder** works without a receipt or download. Pick a permanent folder, confirm the executable and working directory within it, review the detected version and choose an update owner. Save in place on confirmation. Offer **Locate again** if the folder moves.
2. **Set up from Staging** uses the selected receipt and exact asset. Show the proposed destination, space needed, launcher, working directory and bundled files. Copy the entire reviewed distribution into a fresh folder beneath Applications. Preserve relative structure, including Node.js, Python, server, dashboard and runtime files. Keep Downloads and Staging intact.
3. **Validate both paths** using canonical Windows paths and existing ownership checks. Reject links, junctions, traversal, overlapping copies and conflicts with protected profiles, Downloads, Staging, game, native loader, launcher or save locations. Allow legitimate children of the default Applications root. Recheck overlaps when storage or game paths change.
4. **Verify the complete tree**. Existing archive entries record path and size, and payload hashes cover selected files. Add a full relative-path, size and SHA-256 manifest at extraction for portable preparation. Compare source and destination against it, including unexpected files. For old receipts without enough evidence, rebuild the manifest from a verified retained archive or offer restaging. Keep older staged releases usable for ordinary guides. Never silently trust an altered executable.

Preserve archive protections, including the 300 MiB download and 1 GiB extraction limits and the one-time per-attempt prompt above 250 MiB per file. Any failed or cancelled preparation leaves the original app active. Linking, confirming and copying never launch an app.

**Exit check** — link an external copy without moving it, prepare a complete release with nested runtimes and reject a changed EXE, missing support file, unsafe destination and ambiguous launcher.

## 3. Observe and launch the confirmed app

Add typed desktop commands for inspection, linking, opening, launching, preparing, switching and rolling back. Register them in [Tauri](../app/src-tauri/src/lib.rs) and mirror results in [api.ts](../app/src/api.ts). Keep the existing managed-program and installer commands unchanged. Use app IDs and expiring review tokens for actions. Resolve paths in Rust and reject stale app, game, location or executable evidence before acting.

- Show **Launch**, **Open folder**, **Rescan** and **Start alongside game**. Use the selected EXE directly with its confirmed working directory. Reject unreviewed executable changes, script targets, arbitrary command strings and launches from staging. If an updater replaced the EXE, show the new evidence and ask for confirmation before the next launch.
- Extend the [process probe](../crates/core/src/engine.rs) with a separate injectable app check. Match the full executable path and known app-specific tray or child processes under that copy. A matching filename elsewhere or an unrelated Node.js process is insufficient. Show **Running**, **Stopped**, **Missing** or **Check incomplete**. Block duplicate or uncertain launches and switches. Offer a retry after the player closes the tray app.
- Serialize launches per app and guard the gap between spawn and process detection. Recheck active identity and paths immediately before spawning. Avoid a second start when manual Launch and Play overlap.
- In [App.tsx](../app/src/App.tsx) distinguish normal Play from the shared safe-mode path. Bind the successful request to the selected game in the backend. Start each opted-in app once after a successful handoff, even if multiple plugin links reference it. Handoff does not prove a game session started. Report companion failure separately and leave the game alone.

**Exit check** — use a fake probe and a harmless test child to check working directory, path identity, tray behavior, double-click protection, all excluded launch paths and game switching during Play.

## 4. Update the app without losing personal data

| Owner | Workflow |
| --- | --- |
| **Application managed** | Default suggestion for LootGoblin. Use its built-in updater. VIsta offers Launch and Rescan, detects external changes and prompts for a plugin check. |
| **VIsta assisted** | Reuse Download and Stage for the selected asset. Prepare a separate verified copy, review data, switch and retain the previous copy. |
| **Manual** | Show release information, folder shortcuts and Rescan. The player handles the update. |

Show one owner at a time and explain the choice. Changing it cannot disable an app's own updater. Keep source refresh and release downloads explicit. Rescan the active folder on startup, focus return, explicit refresh, observed app exit and completed updates. Coalesce scans, discard stale results and retry unstable reads. Never treat an update in progress as a removal.

### Assisted update and rollback

1. Preview current and proposed paths, versions, affected games, available space, changed files and expected plugin differences. Use a new directory even for a reinstall. Hold a per-app operation lock. Recheck tracker state, running app and relevant game processes before switching.
2. Identify settings, profiles, calibration and progress using reviewed data paths for the supported layout. Show unknown files and collisions. Let the player inspect both folders. Preserve the previous tree as a recovery copy. Copy only approved data into the new tree and verify it. Never merge old programs, scripts, libraries or runtime trees into a new release. If the data layout is unknown, leave both copies intact for manual review.
3. Journal the source, candidate, manifest and phase before copying. Validate again after data transfer. Require **Switch to this copy** and atomically change VIsta's active reference only after verification. Do not redirect shortcuts outside VIsta. Cancel or insufficient space leaves the old selection untouched.
4. On restart, reconcile the journal with the active reference. Offer **Resume review** or **Keep previous copy** for an incomplete switch. Do not launch an unfinished copy or delete either folder. Offer **Roll back** after a switch. Review newer personal data first, preserve both trees and revalidate the previous EXE. A missing or changed previous copy needs review.
5. Invalidate app and affected game scans after switch, rollback or self-update. Recheck the selected game immediately and other associated profiles when selected. Rolling back the program cannot undo a separate game plugin installation.

**Exit check** — inject failure before and after the reference switch, restart VIsta, resume or roll back, and verify user data and original tree hashes. Exercise all three owners.

## 5. Compare the active bundle with each game's plugins

Use [LootGoblin v1.6.3 on VODKA](previews-21-23-plan.md#lootgoblin-case) as a regression fixture. Resolve real layouts from the current project, runner and loader roots. Never hard-code a latest release or assume every version has the same layout.

- **App** — confirm `LootGoblinTracker.exe`. Read a bounded, unambiguous literal `APP_VERSION` in `server/index.js` as text. Never evaluate it. Show the source, observation time and any manual correction. Prefer current files over older receipts. Conflicting or unavailable evidence remains visible.
- **Plugin** — compare each expected ASI and Luau role with the eligible inventory by resolved destination and SHA-256. Show **Matches bundle**, **Different**, **Missing**, **Inactive** or **Check incomplete**. Only call a plugin older when independent release evidence supports it. A shared hash across releases can prove a byte match while leaving the version unknown.
- **Runtime** — distinguish the bundled ScriptHookVI DLL from a standalone install, a VISE compatibility layer and the runtime used by other projects. Show shared users before suggesting changes. Never assign the app release to a runtime or every plugin.
- **Review** — offer **Check game plugins** and the project's **Setup → Plugin** guidance where applicable. Let the player start **Track installation** before updating through the app. Rerun the complete before/after comparison, including unchanged originals, and [link repair](../crates/core/src/manage/recovery.rs). Show findings immediately. Require review for history, links and any file action. Outside tracking, describe the change without naming an installer as its cause.

| Runner evidence | Recommendation |
| --- | --- |
| VODKA with the confirmed bundled runtime and matching active copies | Keep `mods\ScriptHookVI.dll`, `mods\shvi\plugins\auto_tracker.asi` and `scripts\auto_tracker.luau`. Offer review of the extra `plugins\auto_tracker.asi` only if present and eligible. Respect redirected paths. |
| Supported LARPCity or VIctory bridge | Recognize `plugins\LootGoblinScriptHookVI.asi` and `plugins\shvi\plugins\auto_tracker.asi` together. Do not apply the VODKA recommendation. |
| Unknown layout, conflicting runtimes or incomplete inventory | Show observed paths and the missing evidence. Withhold disable guidance. |

**Exit check** — simulate a self-update with a newer app, an unchanged older ASI, a shared DLL and a matching Luau companion. Confirm that the app version changes independently. After a reviewed plugin update, verify the new hash without changing unrelated project links.

## 6. Verify what started during the last launch

Build one structured launch report in Rust and use it for Frameworks, the log viewer, the project drawer and Installations. Keep the existing offline Doctor and SDK checks independent. Retain per-source findings when a combined conclusion is impossible.

### 6.1 Collect bounded evidence

- [Native loader](../crates/core/src/frameworks/native.rs) currently derives Americas Launcher's `logs\game.log` from the legacy runner path. Reuse [Americas detection](../crates/core/src/americas.rs) to support a confirmed standalone `%LOCALAPPDATA%\vodka\vodka.exe` as well. Require a unique match to the active executable, build and resolved paths. A shared launcher log alone cannot select between old and new runners.
- [VISE](../crates/core/src/frameworks/evidence.rs) currently indexes events by lowercased filename. Parse the latest complete bootstrap section of the selected runner's `vise.log` into ordered events and resolve names within the correct loader root. Preserve version observations and existing warning behavior. A Luau startup message cannot establish that an ASI started.
- [ScriptHookVI](../crates/core/src/frameworks/shvi.rs) should resolve the appropriate `shvi\shvi.log` for each recognized native or bridge host. Check core, host and ready markers separately from per-plugin initialization. Require a known success marker for that loader.
- Preserve byte, line and path limits. Skip reparse points and partial records. Detect rotation, truncation, missing startup markers, invalid encodings and changes during reads. Never open a path taken from log text. Expose only recognized, sanitized fields and source names. Keep raw text, identifiers and credentials out of saved summaries.

### 6.2 Correlate sessions conservatively

1. Index each event by game ID, runner, source session, loader, resolved directory and file, with event type, sequence, time when known and associated inventory evidence. Keep both loaders' events even when filenames match.
2. Prefer a shared launch identifier or compatible, unambiguous startup records bound to the same runner and launch window. When logs lack dates or IDs, a bounded observation of one verified runner process lifetime with fresh bootstrap records from both sources can anchor the session. Take pre-launch file identities and log positions where available. Do not infer a shared session from a Play request, adjacent file times or clock-only values alone.
3. Reject ambiguous windows, mismatched builds, intervening starts, recycled process IDs, stale logs and changes to the relevant file or loader since the observation. Keep independently verified facts visible. If a file cannot be associated with the launch, show **Awaiting next launch**.
4. Confirm **Loaded twice** only when two distinct loaders successfully started the same verified plugin during one established launch. Require matching identity and byte evidence for both paths at that launch. A mapped ASI, framework readiness, duplicate line or disk duplicate alone is insufficient.
5. Keep a bounded per-game summary of previous verified findings with source, time when known and relevant path, loader and hash evidence. This is diagnostic history. Never create installation records from log lines. Mark older findings **Previous launch** when the layout changes. Verify a clean next launch only when fresh, complete evidence covers the expected loaders and confirms the intended start.

| Recognized evidence | Message and next check |
| --- | --- |
| Port bind failed, including UDP 8767 in the fixture | Report the symptom and suggest checking other copies or port use. Leave the owner unknown. |
| Nearby-object capability missing | Check the expected host and bundled runtime. Keep this separate from port failures. |
| Initialization failure or missing module | Name the affected plugin and known module when available. Link to dependency review. |
| Repeated plugin-specific crashes | Require explicit attribution across distinct sessions. Ignore repeated lines and unrelated crashes. |
| GameInput unavailable then ready | Show the latest state for that session. Do not infer a Kerosene conflict. |

### 6.3 Reopen a conflict when a copy returns

Extend [conflict review](../crates/core/src/inventory/conflicts.rs) to distinguish a continuously present pair from a removed and later restored copy. Scope **Keep both** to the game, paths, hashes and loader configuration. Invalidate the decision when those change or a complete scan confirms the pair disappeared. Preserve it through incomplete scans, ordinary rescans and unrelated app updates.

A complete rescan with just the intended copy clears the active disk warning immediately. Retain the prior launch result separately. A later return of the extra file, even with identical bytes, reopens review. Show both paths, loaders, evidence and the supported recommendation. Revalidate both files, settings, current game and closed-game state before reversible disable or restore. Never disable a whole framework, shared runtime or companion script.

**Exit check** — replay a confirmed double start, remove the extra copy, rescan with the old logs, verify a clean launch, then restore the same bytes in an app update. The warning must return without claiming a new double start.

## 7. Integrate the screens and refresh behavior

| Surface | What changes |
| --- | --- |
| [Mod Library](../app/src/screens/Discover.tsx) | Keep the existing card size and three action positions. For a portable project compare the active app version to the latest release. A compact plugin warning opens the relevant drawer section. Keep older selections local to the drawer. |
| [Project drawer](../app/src/screens/ModPage.tsx) | Add **Portable application**, **Game plugins** and **Last launch** sections. Show the working folder, EXE, running state, owner, version evidence, launch controls, update review and rollback. Keep normal installation guides and tracking accessible. |
| [Installations](../app/src/screens/Manage.tsx) | One row per project with app and plugin status, including app-only projects. Provide Launch, Open folder and review shortcuts. Reuse the drawer and preserve return focus. |
| [Frameworks](../app/src/screens/Frameworks.tsx) | Separate **On disk** from **Last launch**. Show source, time, evidence and one shared review entry per conflict. Keep reviewed conflicts reachable. |
| [Mod Files](../app/src/screens/MyMods.tsx) and [Settings](../app/src/screens/Settings.tsx) | Keep Mod Files limited to game inventory. Reuse the Applications folder control, explain permanent versus staged copies and show when a storage change leaves existing copies elsewhere. |

Update [release state](../app/src/hooks/downloads.ts), [installation type sorting](../app/src/library.ts) and [destination guidance](../app/src/destinations.ts) together. Count each project once per applicable filter. An installed app with a staged update can appear in both filters. Keep an installed plugin visible even if the app is missing, and show partial setup when only one component is present. Unknown or incomplete checks never imply **Source only** or **Up to date**. Preserve pinned, ahead, incompatible and stale states, exact asset matching and retained ZIP behavior.

Support browsing and inspecting app status without a game. Explain which actions need a game. Keep both themes, English and Dutch labels, keyboard navigation, collapsed navigation, drawer scroll and focus restoration. Reuse existing query invalidation after updates, plugin tracking, conflict resolution and link repairs. Do not display an earlier game's results while switching profiles.

## 8. Acceptance matrix

Use disposable `GTAVISTA_HOME` and `GTAVISTA_LOCALAPPDATA` directories, mock processes, local archives, synthetic logs and offline desktop fixtures. Extend Rust core and Tauri tests, frontend unit tests and [offline Edge scenarios](../scripts/test-preview-network.mjs). Exercise the real Rust operations with fixtures separately from the simulated browser bridge.

| ID | Scenario | Required result |
| --- | --- | --- |
| 23.1 | Upgrade a Preview 22 fixture, link an existing copy, switch runners and move the Applications preference | No migration or lost data. Same app can be associated explicitly with separate game profiles. |
| 23.2 | Prepare a full ZIP, select among multiple programs, try partial staging, tampering, links, overlap and insufficient space | All required files survive a valid copy. Unsafe or incomplete inputs leave the active copy unchanged. |
| 23.3 | Test Launch, tray process, same name elsewhere, missing EXE, inaccessible process, rapid clicks, disabled opt-in and each Play path | Exactly one eligible start with the right working directory. Only successful normal Play triggers opt-in. |
| 23.4 | Exercise all three owners, change owners, interrupt a switch, restart and roll back | Personal data, progress and previous copy survive. No automatic switch, overwrite or competing update. |
| 23.5 | Self-update LootGoblin with an older ASI, unchanged Luau, ambiguous runtime version and an old receipt | App is current while the plugin needs review. Track the plugin update and independently verify the new bytes. Test approval, decline and stale review. |
| 23.6 | Replay matching and unrelated launches, repeated names, mapped-only ASI, repeated lines, time-only records, rotation and changed files | Only one verified session with two distinct successful starts proves a double load. Old and new VODKA evidence stays separate. |
| 23.7 | Replay a port error alone, missing capability, failed initialization, missing module, unrelated crash, repeated attributed crashes and input recovery | Show only supported findings, preserve the latest input state and avoid unsupported attribution. |
| 23.8 | Keep both, rescan, remove the extra ASI, replay stale logs, verify a clean launch and restore the same duplicate | Reviewed state persists while unchanged. Disk warning clears after complete removal and returns after recurrence. Previous launch remains distinct. |
| 23.9 | Compare VODKA, redirected folders, legitimate VISE bridge and a shared runtime with other users | Correct destinations and recommendations. Preserve both frameworks, other plugins and Luau. Repair only an approved missing association. |
| 23.10 | Repeat existing Mod Library, ordinary installer, tracking, conflict, staging, recovery, source, artwork, launcher and framework checks | Both themes and languages remain usable. No regressions in filters, sorting, aliases, offline behavior, rate limits or large-file review. |

## 9. Verify and hand off the local build

Run only during implementation. Preview 22 recorded 322 passing Rust tests with seven opt-in skips, 106 frontend tests and 101 offline Edge scenarios. Use those suites as regression coverage and report actual new counts and skipped checks. Repeat the isolated VISE archive and no-launch preflight checks when the pinned fixture is available.

1. Update the workspace and frontend versions and lockfiles together. Check the Tauri version inherited from `app/package.json`. Keep the release verification key and existing signing behavior. Follow [Windows build instructions](../README.md) with the new target directory.
2. Run from the repository root, stopping on failures. Use an isolated build environment and preserve earlier preview directories.

```powershell
$env:CARGO_TARGET_DIR = Join-Path (Get-Location).Path 'target\preview-23'
Set-Location app
npm.cmd ci
npm.cmd run lint
npm.cmd test
npm.cmd run build
Set-Location ..
node scripts/prepare-diagnostics.mjs
cargo fmt --all --check
cargo clippy --workspace --all-targets --locked -- -D warnings
cargo test --workspace --locked --no-fail-fast
Set-Location app
npm.cmd run package:windows
Set-Location ..
node scripts/test-preview-network.mjs --report-all --screenshots
node scripts/test-preview-resources.mjs
```

3. Check x64 architecture, product version, signing status, both archive manifests, diagnostics, licenses and hashes. Verify the packaged frontend corresponds to the tested assets. Copy the versioned outputs from `dist/` into the preview folder. Leave the installer unexecuted.
4. Document linking, assisted updates, rollback, **Setup → Plugin**, alternate runners and the meaning of each diagnostic in `docs/preview-23.md`. Capture the app drawer, data review, mismatch, double load and next clean launch. Update the roadmap checkboxes only for verified outcomes.

### Expected files under `target/preview-23/`

- `release/gtavista.exe` with diagnostics and licenses
- `packages/GTA-VIsta_0.1.0-preview.23_x64-setup.exe` and its `.sha256`
- `packages/GTA-VIsta_0.1.0-preview.23_x64-portable.zip` and its `.sha256`
- `screenshots/`, `logs/`, `SHA256SUMS.txt` and `verification.md`

**Completion gate** — all acceptance rows have recorded results, regressions are resolved, both payloads verify and the walkthrough matches the shipped UI. Report unsigned binaries, unsupported layouts, gaps in session evidence and the limits of simulated testing. Do not claim live in-game compatibility from fixture results.
