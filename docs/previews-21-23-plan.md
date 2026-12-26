# GTA VIsta plan for Previews 21–23

**Status — Previews 21, 22 and 23 implemented locally.** See the [Preview 21 walkthrough](preview-21.md), [Preview 22 recovery and setup guide](preview-22.md) and [Preview 23 portable app guide](preview-23.md).

**Overall goal.** Make **Mod Library** the place where players manage their own collection. From one grid they can see what is installed, find updates, prepare files and follow a manual installation. **Installations** explains how a project was installed. **Mod Files** shows what is actually in the game. Players choose their sources, launchers, installers and update methods.

## Step 0 — Set a Codex Goal for each preview

When the user asks for a specific preview plan, read this document and the previous preview's verification notes first. When writing the detailed plan, **create a Codex Goal** for that preview using the Goals tool as Step 0 of the plan. Include the preview number, observable user outcomes, numbered sections in scope, behavior to preserve, acceptance checks and expected local build artifacts. Keep the Goal limited to the work the user requested.

Use the Goal to track progress. Record verification results and any unresolved gaps before marking it complete. If asked only to plan, stop after the plan. This roadmap itself does not start a Goal, build or implementation.

| Preview | Intended outcome | Scope | Completion checks |
| --- | --- | --- | --- |
| **21 · Interface and shared inventory** | Browse a compact grid, see where each plugin belongs and review duplicate copies across loaders. | [1](#1), [3](#3), [4](#4), [5](#5), [6](#6), [9](#9), [10A](#inventory-21) | [Preview 21 checks](#check-21) |
| **22 · Sources, locations and installation review** | Enrich projects, open a chosen launcher, identify bundled dependencies, catch new conflicts and repair broken project links. | [2](#2), [8](#8), [10B](#review-22) | [Preview 22 checks](#check-22) |
| **23 · Portable applications and loader diagnostics** | Track apps and plugins independently, detect recurring conflicts and verify what loaded during a game session. | [7](#7), [10C](#logs-23), using the Applications location from [8](#8) | [Preview 23 checks](#check-23) |

Sections 1–9 retain the original numbering. [Section 10](#duplicate-plugins) follows the loader investigation in delivery order. Each preview builds on the same inventory and keeps the earlier checks passing.

## Baseline to preserve across all three previews

- See Preview 20's [library grid](preview-20-discover.png) and [updates view](preview-20-updates.png). Preserve **All**, **Source only**, **Downloaded**, **Staged**, **Installed**, **Up to date** and **Update available**. Counts follow search and count each project once per applicable filter. An installed mod can also have a staged update.
- A retained ZIP for an already staged release does not put it back in the Downloaded filter. Failed or incomplete local checks must not imply Source only. Allow browsing before a game is selected. Keep unknown installed versions visible and editable.
- Preserve local [names and artwork](preview-19-discover.png), [clipboard paste, crop, fit and reset](preview-19-crop.png), original-name search, project links and per-game history. Display changes never rename files, change repository identity or alter version evidence.
- Preserve [installation tracking](installation-tracking.md), [framework rules](framework-rules.md) and [source refresh and rate-limit handling](source-refresh.md). Show verified findings immediately. Ask before saving history or changing links. Keep project and component versions separate, including Wardrobe Studio and UiKit.

<a id="1"></a>
## 1. Retire obsolete trust and testing labels · Preview 21

Preview 20 already omits **Unverified** and **Not yet tested** from cards. Remove the remaining generic labels, explanations and “Can I trust this?” copy from details, Settings, source descriptions and installation dialogs, including translated variants. Identify the provider, repository and author plainly. Move official catalog verification to Settings and explain that the signed catalog supplies build definitions.

Keep warnings for actual incompatibilities, missing dependencies, changed files, failed integrity checks and unsafe archives. Preserve signatures, available hashes, build checks and explicit installer confirmations. Unknown compatibility must never be presented as confirmed support. The evidence labels in installation history describe local file matches and remain useful.

<a id="2"></a>
## 2. Add optional PortWatch information · Preview 22

The investigation found over 300 listings, including [ExtendedShops](https://portwatch-vi.xyz/mods/#extendedshops), [Real Car Logos](https://portwatch-vi.xyz/mods/#real-car-logo-and-brand) and [LootGoblin Tracker](https://portwatch-vi.xyz/mods/#lootgoblin-tracker). The [site code](https://github.com/4lwayz/portwatch-vi/blob/main/assets/js/mods-app.js) combines a [repository snapshot](https://portwatch-vi.xyz/data/mods.json) refreshed about every two hours with [live Lab information](https://portwatch-vi.xyz/api/lab/mods). These were observations during the investigation. Recheck the data format and reuse terms before public distribution.

1. Accept a PortWatch mod URL in **Add Source** or **Link PortWatch** on an existing project. Resolve the fragment locally against the listing ID. For example, the ExtendedShops link resolves to the GitHub repository **iMex6K/ExtendedShops**.
2. Preview the repository and available fields. Suggest existing matches by exact canonical repository, including approved aliases. Confirm before linking or importing. Avoid duplicate sources. Leave ambiguous or unsupported matches for review.
3. Keep the PortWatch link separate from primary, fallback and installer repositories. GitHub and GTA Hub remain authoritative for releases, assets and downloads. PortWatch metadata cannot override local evidence or select an executable.
4. Offer a friendly name, author, short and full descriptions, installation excerpts, banner, icon, screenshot gallery, build reports, release context, author verification and community likes when available. Show attribution and a link back. Label community reports as observations. Keep social information in the drawer.
5. Apply display values field by field in this order — **local override → linked PortWatch information → repository → VIsta placeholder**. Preserve existing names and pasted images. Resetting an override or unlinking PortWatch reveals the next available value.
6. Cache shared feeds once across projects, respect server cache and retry instructions, and reuse last-known data offline. Avoid one request per card. Handle removed listings, malformed data and missing images without disrupting repository checks. Present remote text safely and load images only through reviewed image handling.

<a id="3"></a>
## 3. Give each page one clear purpose · Preview 21

| Preview 20 | Proposed navigation, in order | What belongs here |
| --- | --- | --- |
| Discover | **Mod Library** | Sources, collection, downloads, staging, manual installation and updates |
| Frameworks | **Frameworks** | Loaders, dependencies, conflicts and build compatibility |
| Manage | **Installations** | Linked projects, grouped files, installation methods, versions, tracking and history |
| My Mods | **Mod Files** | Individual DLL, ASI and Luau files, including recognized nested plugins. Show each loader and path, with toggles only for supported files. |
| Settings | **Settings** | Games, paths, sources, API usage, preferences and application configuration |

**Hide Mod Lists for now.** The feature is pending review. Remove it from both sidebar modes and other visible entry points. Do not open or import a list from a startup or runtime deep link while hidden. Preserve existing list data and code for later review. Ordinary mod links must still open the correct project.

Update navigation labels, headings, empty states, help, shortcuts and cross-page links consistently. Preserve underlying identifiers and saved data. Retain Installations as a separate page for these previews. Revisit consolidation only after evaluating the drawer.

<a id="4"></a>
## 4. Collapse the left sidebar · Preview 21

Add a toggle beside the logo. Remember the preference across restarts. Aim for roughly 230 px expanded and 60 px collapsed.

| Expanded | Collapsed |
| --- | --- |
| Icons and text | Icons with accessible names, tooltips and visible keyboard focus |
| Full game selector and mod count | Game popover with the same selection and status |
| Play and Play without mods | Play icon with access to both actions |
| Notification counts | Compact issue indicators |
| Settings and version | Settings icon with access to version information |

Keep **Add Game** accessible without an active game. Reserve room in the game controls for Preview 22's **Open Launcher**. Test title-bar alignment, keyboard use and the combination of collapsed navigation and open details.

<a id="5"></a>
## 5. Open project details on the right · Preview 21

Selecting a card opens an independently scrolling drawer around 420–480 px wide. Keep the grid mounted with its search, sorting, filters and scroll position intact. Selecting another card updates the same drawer. Escape or the close button returns focus to the originating control.

Dock the drawer when at least two usable card columns fit. Overlay it on narrower windows. Provide a full-width option for long installation instructions and galleries. Reuse it for linked projects opened from Installations, Mod Files and mod deep links.

    Navigation    Mod Library                         Project details        ×
    ──────────    ───────────────────────────────     ────────────────────────
    Library       Search · Sort · Add Source          Banner · Name · Author
    Frameworks    Status filters and counts           Overview · Screenshots
    Installations                                     Versions · Requirements
    Mod Files     [ Card ]  [ Card ]  [ Card ]        Installation · Tracking
                  [ Card ]  [ Card ]  [ Card ]        Sources · History
    Settings                                          Folders · Actions

Include full descriptions, popularity, artwork editing, release selection, saved versions and dates, requirements, installer detection, instructions, tracking, history and folder shortcuts. Show the [recommended destination and conflict review](#inventory-21) alongside the relevant files. Preserve existing source and project actions. Add PortWatch and portable app details in their respective previews.

<a id="6"></a>
## 6. Compact cards and explicit actions · Preview 21

Keep the banner with one status badge, editable name, author, version comparison and one action row. Move the current content below the comparison, secondary version lines, description and popularity into the drawer. Keep a small actionable warning for blockers and duplicate plugins. Open the affected files in the drawer without adding more rows to the card. Measure how many cards fit at the same window size as Preview 20.

    ┌─────────────────────────────────────┐
    │ Update staged                       │
    │            Cover image              │
    ├─────────────────────────────────────┤
    │ ExtendedShops                    ✎  │
    │ by iMex6K                           │
    │ Installed  1.2.0  │ Latest  1.2.1   │
    │ [✓ Download]  [✓ Stage]  [Update]   │
    └─────────────────────────────────────┘

The example versions are illustrative. Use three fixed positions. The last action changes between **Install**, **Reinstall** and **Update**. Determine completion from the actual target release and asset. A retained older ZIP or a different asset with the same tag cannot satisfy a newer step.

| State | Download | Stage | Final action |
| --- | --- | --- | --- |
| Source only | Download | Disabled | Disabled |
| Downloaded | Done | Stage | Disabled |
| Staged | Done if retained | Done | Install |
| Installed and current with files retained | Done | Done | Reinstall |
| Newer release available | Download | Disabled | Update pending |
| Update downloaded | Done | Stage | Update pending |
| Update staged | Done if retained | Done | Update |

- Completed steps show a checkmark. Explain disabled actions. If a file is missing, offer the missing step when needed. Retain access to valid staged files even if the ZIP is gone. Respect pinned, unknown, ahead, incompatible and stale versions.
- Separate saving a download from staging in the backend. Preserve Preview 20's default with **Automatically stage after downloading** enabled. When off, stop after saving. Support staging or retrying intact downloads offline.
- Retain the [large-file prompt](preview-18-staging.png) once per staging attempt above 250 MiB per file. Keep the 300 MiB download cap, 1 GiB extraction cap and existing archive protections. Declining leaves the download intact.
- Installation actions open the appropriate manual guide or tracked workflow. Explain each recommended destination for the selected runner and identify any files the installer manages. Never run an installer just because it was detected. Downloading, extracting or closing an installer alone cannot establish installation success.

| Miami palette | Meaning |
| --- | --- |
| Mint green | Completed |
| Bright teal | Available action |
| Sunset orange | Update available |
| Lavender | Source linked |
| Muted slate | Unavailable action |
| Coral red | Error or incompatibility |

Pair color with icons and text. Check both themes, keyboard navigation and long translated labels.

<a id="7"></a>
## 7. Manage portable applications and game plugins · Preview 23

Offer **Automatic detection**, **Manual file copy**, **EXE installer**, **Batch/CMD installer**, **PowerShell installer**, **Portable application** and **Portable application with game plugins**. Preserve existing tracked installer formats. Let the player correct the suggested type. A package with several programs and scripts needs an explicit choice.

### Reference case — LootGoblin Tracker

The [author's instructions](https://github.com/Matotoru/LootGoblinTracker#readme) describe a complete portable ZIP, a background tray app and a separately installed plugin. At the time of investigation, [v1.6.3](https://github.com/Matotoru/LootGoblinTracker/releases/tag/v1.6.3) still called for checking **Setup → Plugin** after an update. Use this as a test case, never as a hard-coded latest version.

| Component | What VIsta should track or preserve |
| --- | --- |
| LootGoblinTracker.exe | Confirmed launcher for the companion app, working folder and running status |
| server/index.js | Possible app version from the [APP_VERSION declaration](https://github.com/Matotoru/LootGoblinTracker/blob/main/server/index.js), read as text without executing code |
| auto_tracker.asi and auto_tracker.luau | Relevant installed plugin or VISE integration for the selected game, compared with the matching bundle |
| ScriptHookVI | Record the runtime shipped with the app separately from standalone frameworks, compatibility layers and any shared users of that runtime. |
| Node.js, Python, dashboard and runtime folders | Parts of the complete distribution that must stay together |
| Local configuration, profiles, calibration and progress | Personal data to preserve across upgrades |
| [Built-in updater](https://github.com/Matotoru/LootGoblinTracker/blob/main/server/self_updater.js) | Preferred update owner for LootGoblin |

### Installation and updates

1. **Link existing folder** in place or prepare the entire reviewed release in a permanent, writable Applications folder. Confirm the executable and working directory. Keep the running copy outside disposable release staging. Never silently move an existing installation.
2. Store the app path, observed version and running state separately from game-specific plugin files, versions and evidence. Allow manual correction when evidence is missing. Show whether the plugin matches the current app bundle or needs review.
3. Offer explicit **Launch**, **Open folder** and optional **Start alongside game** controls. Keep automatic start off by default. Avoid duplicate launches, account for tray processes and avoid overwriting a running app or active game plugin.
4. Choose one update owner per app. Preserve personal data, review changes and rescan the active folder after an update. If the app updates itself, reconcile its version independently of old staging receipts. Prompt for a plugin check when needed. Keep tracking and link changes subject to review.

| Update mode | Behavior |
| --- | --- |
| **Application managed** | Prefer the app's own updater for LootGoblin. VIsta observes changes and checks game plugins separately. |
| **VIsta assisted** | Download and stage a complete new release. Guide the player through a reviewed update with a recovery copy for data at risk. |
| **Manual** | Notify the player and leave installation and updating to them. |

Use the [shared inventory](#inventory-21) when linking or updating an application. After an app or plugin update, rerun [conflict and project-link checks](#review-22) and use [loader diagnostics](#logs-23) to verify the next launch. See the [LootGoblin regression case](#lootgoblin-case).

<a id="8"></a>
## 8. Game, launcher and storage locations · Preview 22

Separate **Game locations** for the selected game from **VIsta storage**. Support manual configuration even if Americas Launcher has never been installed. Keep launcher, runner and game paths distinct.

| Per-game setting | Purpose or example |
| --- | --- |
| **Launcher folder** | Directory of the player's chosen launcher and its default working directory |
| **Launcher application** | Exact executable selected by the player, including a third-party or standalone launcher |
| **Game folder** | Directory containing `game_scarlett_master.exe` |
| **Runner folder** | Directory containing the selected runner, such as `vodka.exe` |
| **Saves folder** | User example — `%LOCALAPPDATA%\larp\data\<profile>` |
| **Mods folder** | Active mods directory, including a configured redirect |
| **Plugins folder** | Active plugins directory for the runner |
| **Scripts folder** | Active scripts directory for the runner |

- Feed confirmed loader folder changes into the [shared inventory](#inventory-21). Discard outdated scan results and pending actions when the game or its paths change. Rescan before proposing link repairs. Keep launcher, save and storage locations out of plugin discovery.
- Offer **Copy Path**, **Open Folder**, **Browse** and **Reset** as appropriate. For the application, browse for an executable and open its containing folder. Distinguish detected values from overrides. Validate paths and show actionable missing-path messages.
- Suggest values from a matching Americas Launcher configuration when available. Respect manually selected alternatives. Suggest `%LOCALAPPDATA%\larp\data\<profile>` only when appropriate and present. Allow different save profiles and game layouts. Keep save paths as references for setup. Do not modify saves or give installers automatic access.
- Add **Open Launcher** to the active game controls in both sidebar modes. Launch only on explicit request using the configured executable and working folder. Revalidate both at launch. If missing, offer to locate them. Preserve **Play**, **Play without mods**, build-specific launchers and existing Americas Launcher behavior for matching builds. Opening the launcher alone must not change mod state.

| VIsta storage | Purpose |
| --- | --- |
| Downloads | Saved original release files |
| Staging | Extracted packages for inspection and manual setup |
| Applications | Permanent portable app installations, configured in Preview 22 and used in Preview 23 |

For example, the player could choose sibling folders under `C:\Games\GTA VIsta\` with the active tracker in `Applications\LootGoblinTracker\`. Keep storage away from game, save and launcher files. Changing a path must never silently move or delete files.

<a id="9"></a>
## 9. Expand sorting options · Preview 21

Default to **Name A–Z** and remember the last selection. Apply sorting to the current search and status filter. Use the displayed name as a stable tie-breaker, then the project key. Place unknown dates last.

| Sort | Behavior |
| --- | --- |
| Name A–Z / Z–A | Honor custom display names |
| Updates first | Prioritize confirmed newer releases, including downloaded or staged updates |
| Recently added | Record when the user links a source. Leave unknown historical dates blank. |
| Recently downloaded | Use download receipts |
| Recently installed | Use known installation dates |
| Recently updated | Use repository release dates |
| Author | Group by developer |
| Installation status | Group by the displayed lifecycle state |
| Installation type | Use detected or selected method, including portable types in Preview 23 |
| Source | Group by repository host, such as GitHub or GTA Hub |
| Popularity | Use available download counts |
| Category | Group by mod category without restoring category tabs |

Preview 20's **New** sort uses repository creation or earliest release. Keep it distinct from **Recently added**. Never infer a local installation date from a download or publication date.

<a id="duplicate-plugins"></a>
## 10. Track plugins across loaders · Previews 21–23

VIsta should show where each plugin is installed, which packages contain matching files and which loader started it during the last game session. Each finding needs its own evidence.

Preview 20 already hashes files during tracked installs and checks repeated ASI names in Frameworks. Its regular file list misses some nested plugins. In the LootGoblin investigation, tracking recorded the correct nested ASI but only the extra copy was eligible for project linking. The work below closes that gap for ordinary mods and portable apps alike.

<a id="inventory-21"></a>
### 10A. Share the inventory and catch duplicates · Preview 21

**1. Scan known loader directories.** Give Mod Library, Frameworks, Installations, Mod Files and installation tracking one read-only inventory per game. Include manually placed files and existing VIsta deployments. Use the configured paths already available in Preview 20. Record each file's relative path, loader, enabled state, hash when available and supporting evidence. Distinguish files found on disk from plugins eligible to run.

- Resolve the active runner, configured redirects, additional search paths, loader preferences and documented nested folders. Count overlapping paths once. Check for nested plugins even before the first launch.
- Respect scan limits and skip links. Report incomplete or inaccessible roots as **Check incomplete**. Keep libraries, examples, supporting assets, disabled files, backups, staging, downloads and portable originals out of active counts. For example, `scripts\lib` can supply many helpers without adding playable mods.
- Keep newly recognized paths read-only unless a specific operation is supported. Discovery alone must never expand what bulk toggles, safe mode or uninstall can change.

**2. Recommend destinations in the installation guide.** Show the target path and reason for each file. Combine the selected runner, reviewed framework rules, known package layout, plugin interfaces and the author's instructions. Explain any difference from the generic instructions. Ask the player to review uncertain destinations. Never move files automatically.

| Example on VODKA | Typical destination | Reason |
| --- | --- | --- |
| Native DLL | `mods\` or the configured native search folder | [VODKA native loading](https://github.com/skuza-oss/vodka#mods) operates independently of VISE. |
| VISE plugin or compatible ViceHook ASI | `plugins\` | [VISE's ViceHook bridge](https://github.com/letilav0/VISE/blob/v0.9.5/docs/compat-layer.md#L16-L22) can host Gloves and StashBag. Their UI folders can remain under `mods\`. |
| VISE Luau entry script | `scripts\` | Check that the Luau plugin is enabled. |
| LootGoblin ScriptHookVI runtime and native plugin | `mods\ScriptHookVI.dll` and `mods\shvi\plugins\auto_tracker.asi` | Follow the selected runner's layout in the [regression case](#lootgoblin-case). |
| Portable program | Separate Applications folder or linked existing folder | Keep the program outside game loader paths. Preview 23 adds the installation workflow. |

**3. Compare SHA-256 hashes across eligible load paths.** Reuse existing file hashes when still valid. Compare across loaders even when filenames differ. Only warn when there is evidence of conflicting files or load paths.

| Evidence | What to show |
| --- | --- |
| Same filename and bytes at distinct enabled load paths | **Duplicate plugin detected** with both paths and loaders |
| Different names, identical bytes | **Possible renamed duplicate** for review |
| Same name, different bytes | **Possible version conflict** with available version evidence |
| Only one eligible copy, or a disabled, staged or backup copy beside it | No active duplicate warning |
| Matching names but different roles, such as an ASI and a Luau companion | Show both components under the project |

Surface one finding in Frameworks, the affected installation and the project drawer. **Review conflict** shows both files, versions, evidence and which copy to keep when known. Let the player **Keep both**. Offer a reversible **Disable duplicate** only for a confirmed, supported target. With the game closed, recheck the active game, loader settings, both paths and both hashes before acting. If anything changed, cancel and rescan. Never disable an entire project, shared loader or companion script to fix one copy. Offer restore and refresh all views after a toggle or external change.

<a id="review-22"></a>
### 10B. Explain dependencies and review installation changes · Preview 22

**4. Identify bundled dependencies.** In Frameworks, show the component's own version, supported interface (ABI), distribution source, dependent projects, optional or required role and update responsibility separately. Compare installed paths and hashes against manifests and original package entries. Use **Matches bundled runtime** when the files match but the installer or exact release is uncertain.

- VISE's ViceHook compatibility layer, standalone ViceHook and an optional trainer such as Kerosene have different roles. A reference in credits alone establishes no dependency.
- LootGoblin v1.6.1, v1.6.2 and v1.6.3 supplied identical ScriptHookVI DLLs. Its Luau file matched two releases. Only the observed ASI uniquely matched v1.6.3 among those receipts. Never assign that package version to ScriptHookVI, or Wardrobe Studio's version to UiKit.
- Identify shared users before recommending updates or removal. Preserve the author's specialized runtime when appropriate and leave uncertain ownership unresolved.

**5. Warn before saving an installation.** Compare the complete loader inventories at tracking start and finish. The list of changed files omits an unchanged original. Warn in **Finish and review** before **Save installation** or **Save and link project** if an addition, overwrite or re-enable creates a second eligible copy. Show which file existed first and leave the extra copy unselected for linking. Keep history approval separate from any file action.

A unique matching file that disappeared at its old path and appeared elsewhere is a move. Record both paths. Distinguish an existing duplicate from one introduced during tracking. A rescan outside tracking can identify a current duplicate without attributing it to an installer.

**6. Repair missing project links.** If a linked file disappears, look for a single eligible survivor with the same hash, compatible loader and supporting project evidence. Show the old and proposed paths, framework, version and reason. Offer **Repair project link** or **Leave unchanged**. Revalidate before saving. Update only the approved association, preserving original history, other files, version overrides and project identity. Never rewrite history or silently transfer ownership. Require manual review for ambiguous, shared, changed or already claimed files.

When the player removed the duplicate LootGoblin ASI, the saved project still referenced `plugins\auto_tracker.asi`. Offer to replace that association with `mods\shvi\plugins\auto_tracker.asi` while retaining `scripts\auto_tracker.luau`. The remaining plugin should be visible even if the player declines the repair.

<a id="logs-23"></a>
### 10C. Verify the last launch and catch recurring conflicts · Preview 23

**7. Expand recognized loader diagnostics.** Reuse bounded readers for Americas Launcher's `game.log`, `vise.log` and the appropriate ScriptHookVI log. Match events by loader, resolved directory, file and launch. Repeated filenames across loaders must not hide either event. Use the selected runner and reliable startup evidence to correlate sessions. Show the source and time when known. Modification times alone cannot prove that two messages came from the same launch.

| Evidence | Diagnostic |
| --- | --- |
| Same verified plugin started by two loaders during one launch | Confirm double loading for that session. Distinguish a mapped file from a successful start. |
| Port binding failed, or a specialized capability is missing | Report the symptom and suggest checking other copies or the expected runtime. A port error alone cannot identify its owner. |
| Initialization failure, missing module or repeated plugin-specific crashes | Show the relevant failure and dependency or stability check. Avoid attributing unrelated crashes to the plugin. |
| Controller unavailable, then ready | Show the latest state. An input warning alone cannot establish Kerosene as the cause. |
| Files changed after launch, or session evidence is incomplete | Label older findings **Previous launch** or **Awaiting next launch**. Keep current disk findings separate. |

Clear the active duplicate warning on a complete rescan once only the intended copy remains. Retain prior warnings as history until fresh evidence can verify the new launch. After a portable app updates itself, repeat the inventory and link checks. Warn again if it restores a second active copy.

<a id="lootgoblin-case"></a>
### Regression case — LootGoblin Tracker v1.6.3 on VODKA

In the observed setup, VISE and ScriptHookVI both started byte-identical copies of `auto_tracker.asi`. The ScriptHookVI copy could not bind the local command port (UDP 8767). The VISE-hosted copy lacked the bundled runtime's nearby-object feature. This is an example for synthetic tests. Always check current files and runner settings before recommending a change.

| Path relative to the VODKA runner | Expected decision for this example |
| --- | --- |
| `mods\ScriptHookVI.dll` | Keep the [bundled VODKA runtime](https://github.com/Matotoru/LootGoblinTracker/blob/v1.6.3/server/vodka_manager.js#L602-L636) and identify other users before any update or removal. |
| `mods\shvi\plugins\auto_tracker.asi` | Keep the plugin managed by LootGoblin. Its [nearby-object scan](https://github.com/Matotoru/LootGoblinTracker/blob/v1.6.3/plugin/cpp/auto_tracker.cpp#L1181-L1189) uses the bundled runtime. |
| `plugins\auto_tracker.asi` | If both paths are active and verified, recommend disabling this additional VISE-loaded copy. |
| `scripts\auto_tracker.luau` | Keep the separate companion script. Its matching name is expected. |
| `vise.log` and `mods\shvi\shvi.log` | Compare startup records for the same session and check the [command socket warning](https://github.com/Matotoru/LootGoblinTracker/blob/v1.6.3/plugin/cpp/auto_tracker.cpp#L1994-L2000). |

For other runners, resolve the [actual layout](https://github.com/Matotoru/LootGoblinTracker/blob/v1.6.3/server/vodka_manager.js#L187-L221) first. The experimental VISE bridge on supported LARPCity and VIctory setups can legitimately use `plugins\LootGoblinScriptHookVI.asi` and `plugins\shvi\plugins\auto_tracker.asi`. Do not apply the VODKA recommendation to those paths.

## Acceptance checks for future preview plans

<a id="check-21"></a>
### Preview 21

These checks use isolated Rust fixtures and simulated desktop data in Edge. They do not assert live gameplay compatibility. See the [library](preview-21-library.png), [installation guide](preview-21-guide.png) and [conflict review](preview-21-compare.png).

- [x] Verify labels, navigation and both sidebar modes. Exercise hidden list links and ordinary mod links at startup and while running.
- [x] Verify drawer focus, scrolling and state preservation at 960 × 620, 1280 × 820 and wider. Compare card density against Preview 20. Check both themes and supported languages.
- [x] Exercise every action state with auto-stage on and off, including offline retries, declined staging, missing files, alternate assets, staged updates, unknown versions and blocked installations.
- [x] Verify all sorts, saved preferences, filter counts, custom artwork and naming, grouped projects, tracking and individual file controls.
- [x] Compare all four views before first launch and after a rescan. Include a nested ScriptHookVI plugin, redirected native folder, overlapping roots, missing permissions, a VISE-hosted ViceHook plugin and its UI assets. Confirm the guide explains each destination and scan coverage leaves bulk actions unchanged.
- [x] Test identical and renamed copies, different bytes under one filename, inactive loaders, backups, staged originals, libraries, examples and companion scripts. Verify cancel, keep both, changed files during review, disable, restore and external removal across all views.

<a id="check-22"></a>
### Preview 22

See the [installation comparison](preview-22-compare.png), [game locations](preview-22-locations.png), [PortWatch drawer](preview-22-portwatch.png), [bundled runtime](preview-22-bundles.png) and [conflict review](preview-22-review.png). These checks use isolated files, a harmless launcher fixture and simulated desktop commands. The live game and third-party installers were left closed.

- [x] Resolve ExtendedShops from its fragment, match an existing project without duplication and preserve local overrides. Test missing entries, ambiguous matches, broken images, offline cache and rate limits.
- [x] Test a matching Americas Launcher setup, a manually configured third-party launcher and a game with no launcher. Check invalid paths, per-game isolation, both sidebar modes and existing Play behavior.
- [x] Use isolated sample paths and a harmless test executable to verify the chosen working directory. Verify no save files or launcher settings are changed.
- [x] Switch games and change loader paths. Verify old results and actions expire. Check that a runtime reused by several releases retains independent version, distribution, ownership and update information.
- [x] Track an unchanged original plus a new copy, a move, a re-enable, an overwrite and a pre-existing conflict. Warn before saving a newly introduced duplicate. Canceling review must leave files, links and history unchanged by VIsta.
- [x] Reproduce the missing LootGoblin link. Verify accepting, declining and retrying repair, ambiguous matches and file changes during review. Preserve the Luau link and original history.

<a id="check-23"></a>
### Preview 23

See the [project drawer](preview-23-app.png), [personal data review](preview-23-data.png), [Installations](preview-23-manage.png), [plugin comparison](preview-23-plugins.png), [double start](preview-23-double.png) and [subsequent single start](preview-23-clean.png). The [implementation plan](preview-23-plan.md#8-acceptance-matrix) maps to ten isolated scenarios recorded in `target/preview-23/verification.md`. The checks use sample profiles, a harmless local companion and synthetic launch records. Live gameplay remains untested.

- [x] Test linking an existing app and setting up a new portable copy. Exercise all three update modes, a running tray process, missing files, interrupted updates and recovery.
- [x] Simulate LootGoblin updating itself while the game plugin stays older. Detect the mismatch, preserve settings and progress, then verify the plugin independently after a reviewed update.
- [x] Replay matching and unrelated loader sessions, a mapped plugin that never starts, a port failure alone, a missing capability, input recovery and a stale log after removal. Confirm only one verified launch with both starts establishes a double load.
- [x] Simulate an app update that reintroduces a duplicate. Check both paths and the recommended copy, clear the disk warning after removal, then verify the next clean launch. Cover the legitimate experimental VISE bridge and preserve both frameworks and their other plugins.
- [x] Confirm ordinary mods, manual installers, shared frameworks and previously staged releases still work. Never launch a real installer or change a live game as part of automated checks.

### Shared verification and handoff

For each authorized implementation, use isolated test profiles and fixtures. Run the relevant frontend, Rust, offline Edge and packaging checks in the [build documentation](../README.md). Keep separate local builds in **target/preview-21/**, **target/preview-22/** and **target/preview-23/**. Preserve previous previews. Verify the executable, installer, portable ZIP, resources and checksums. Record screenshots, test results, known limitations and signing status for the next plan. Do not install or publish a preview as part of packaging.

### Starting points in the Preview 20 code

| Area | Files to inspect when planning |
| --- | --- |
| Navigation, deep links and sidebar | [App.tsx](../app/src/App.tsx), [links.ts](../app/src/links.ts), [index.css](../app/src/index.css) |
| Cards, release status and details | [Discover.tsx](../app/src/screens/Discover.tsx), [DiscoverVersions.tsx](../app/src/screens/DiscoverVersions.tsx), [ModPage.tsx](../app/src/screens/ModPage.tsx), [releases.ts](../app/src/releases.ts) |
| Downloads and manual tracking | [downloads.ts](../app/src/hooks/downloads.ts), [packages.rs](../crates/core/src/packages.rs), [installation.rs](../crates/core/src/installation.rs) |
| File inventory and loader rules | [engine.rs](../crates/core/src/engine.rs), [manage.rs](../crates/core/src/manage.rs), [frameworks.rs](../crates/core/src/frameworks.rs), [resolution.rs](../crates/core/src/frameworks/resolution.rs) |
| Tracked changes and link review | [snapshot.rs](../crates/core/src/installation/snapshot.rs), [Installation.tsx](../app/src/components/Installation.tsx), [data.ts](../app/src/hooks/data.ts) |
| Framework evidence and loader logs | [evidence.rs](../crates/core/src/frameworks/evidence.rs), [native.rs](../crates/core/src/frameworks/native.rs), [shvi.rs](../crates/core/src/frameworks/shvi.rs) |
| Source identity and appearance | [repositories.rs](../crates/core/src/repositories.rs), [appearance.ts](../app/src/hooks/appearance.ts), [manageAppearance.ts](../app/src/screens/manageAppearance.ts) |
| Settings and launching | [Settings.tsx](../app/src/screens/Settings.tsx), [americas.rs](../crates/core/src/americas.rs), [session.rs](../crates/core/src/session.rs), [engine.rs](../crates/core/src/engine.rs) |
