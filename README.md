# GTA VIsta

GTA VIsta is an independent Windows x64 mod manager based on [aVIary](https://github.com/CrumbleCode/aVIary). Choose the installer or portable ZIP from the [latest release](https://github.com/DeadshotOMEGA/GTA-VIsta/releases/latest). Automatic application updates are disabled.

## Keyboard discovery in 0.2.4

For missing keyboard shortcuts, [inspect a configuration file, review plugin hints or record an observation](docs/keyboard-discovery.md). VIsta keeps these checks local. The scanner recognizes more Lua and Luau shortcuts and filters out controller and mouse settings.

Custom covers now use a 16:9 frame. VIsta also recognizes the portable installation method saved with a project or file.

## [Keyboard groups and linked LootGoblin settings in Preview 33](docs/preview-33.md)

Switch keyboard groups in **Key Bindings** to see standard keys and the numeric keypad. Rescan after changing shortcuts in a linked LootGoblin Tracker.

## [Installation and storage in Preview 32](docs/preview-32.md)

Review staged shortcuts before installing. Wait for the first snapshot, then use the folders VIsta opens. Settings controls how many downloaded and staged versions to keep after a successful save.

## [GitHub connection](docs/github-connection.md)

In **Settings → API Usage**, connect a public-only GitHub token or sign in with a device code. The local OAuth option requires a registered app's public client ID. Anonymous access remains available.

## [Project review in Preview 31](docs/preview-31.md)

Open **Mod Library → Needs Review** to see projects and sources that need attention. Select an issue count to inspect the installed files, compare the release, or record a decision. Dismiss individual source notifications with **×** and restore them in **Settings → Mod sources**.

## [Key Bindings in Preview 30](https://github.com/DeadshotOMEGA/GTA-VIsta/blob/49d26447e87db59f2539a428a1202c423e60d4eb/docs/preview-30.md)

Open **Key Bindings** and select a function key. **Add Binding** records an observation for your current game, even if the mod is unknown. In **Project Details → Current Installation**, **Search README** looks for documented shortcuts in one repository. Select the findings you want to keep. Both actions leave your mod files alone.

For supported settings, choose **Edit in VIsta → Preview change** to see the exact change and any overlaps before saving. **Settings → Storage → Key binding backups** has the original configuration and recent copies. You can also export a printable HTML reference, a CSV spreadsheet or a JSON backup. See the [walkthrough and recovery guide](https://github.com/DeadshotOMEGA/GTA-VIsta/blob/49d26447e87db59f2539a428a1202c423e60d4eb/docs/preview-30.md) for supported formats and limits.

## Project Details in Preview 29

Open a Mod Library card and use **Overview**, **Guide**, **Installation** or **Source** in the drawer. Choose a target version in **Install & Update Guide**. The action buttons, release notes, folder shortcuts and tracking use that selection. **Current Installation** still shows what VIsta found for the active game. The library card keeps the latest target.

See the [Preview 29 guide and screenshots](https://github.com/DeadshotOMEGA/GTA-VIsta/blob/49d26447e87db59f2539a428a1202c423e60d4eb/docs/preview-29.md) for version comparisons, installation types, README checks, author warnings, shared components and portable applications.

## Key Bindings in Preview 28

Open **Key Bindings** below **Mod Files** to inspect **F1–F12** for the active game. Select **F10**, for example, to compare a runner default with a framework shortcut and a script check. Open a row to see the source, confidence and context. A **Configured** value comes from local settings, **Declared** means a script checks the key, and **Default · may differ** is a fallback. **Needs verification** flags uncertain evidence.

The badge counts unresolved keys. **Keep both** or **Keep all** records your decision for that game and evidence. Choose **Reviewed → Reopen** to bring the warning back. Changes to the participating files can also reopen it. Scanning works offline and leaves controls unchanged. Preview 30 distinguishes **Editable**, **Configure in mod** and **Read-only**. Compiled or dynamic shortcuts may be invisible, so **Available** means no known assignment in the scanned files.

See the [Preview 28 guide and screenshots](https://github.com/DeadshotOMEGA/GTA-VIsta/blob/49d26447e87db59f2539a428a1202c423e60d4eb/docs/preview-28.md) for the F10 walkthrough, scan limits and recovery steps.

## Mod Library filters in Preview 27

The [status filters](#library-filters) now count each mod at its furthest step. **Downloaded** shows mods waiting for staging and **Staged** shows mods waiting for their first installation. Look under **Update available** for updates to installed mods, including updates you already staged.

## Larger ZIPs in Preview 26

**Download** and **Import ZIP** in Mod Library now accept ZIP files up to **512 MiB**. A file inside a ZIP that exceeds 250 MiB still needs permission to extract. If a release exceeds the transfer limit, VIsta shows the limit in the dialog.

## [Mod Library colours in Preview 25](https://github.com/DeadshotOMEGA/GTA-VIsta/blob/49d26447e87db59f2539a428a1202c423e60d4eb/docs/preview-25-status.png)

**Staged** is gold in both themes. **Downloaded** is blue, **Installed** and **Up to date** are green, and updates stay orange even when the new version is staged. The library card check marks on Download and Stage use their matching colours. In the project drawer, purple identifies the staged step and installer-managed components.

## [Import a ZIP in Preview 24](https://github.com/DeadshotOMEGA/GTA-VIsta/blob/49d26447e87db59f2539a428a1202c423e60d4eb/docs/preview-24.md)

Already downloaded the author's ZIP? Open the project in **Mod Library**, select the matching release and choose [Import ZIP](https://github.com/DeadshotOMEGA/GTA-VIsta/blob/49d26447e87db59f2539a428a1202c423e60d4eb/docs/preview-24-import.png). **Move** transfers it into VIsta Downloads after verification. **Copy** also keeps the original. VIsta follows your automatic staging preference. You can also [import a supported framework ZIP](https://github.com/DeadshotOMEGA/GTA-VIsta/blob/49d26447e87db59f2539a428a1202c423e60d4eb/docs/preview-24-framework.png) using cached release information.

## [Portable applications in Preview 23](https://github.com/DeadshotOMEGA/GTA-VIsta/blob/49d26447e87db59f2539a428a1202c423e60d4eb/docs/preview-23.md)

Open a project in **Mod Library** and choose **Portable application** or **Portable application with game plugins**. [Link an existing folder](https://github.com/DeadshotOMEGA/GTA-VIsta/blob/49d26447e87db59f2539a428a1202c423e60d4eb/docs/preview-23-app.png) or prepare a permanent copy from Staging. **Installations** gives you shortcuts to launch and inspect it.

- For **LootGoblin Tracker**, use **Application managed** for its own updater. Check the [game plugins](https://github.com/DeadshotOMEGA/GTA-VIsta/blob/49d26447e87db59f2539a428a1202c423e60d4eb/docs/preview-23-plugins.png) separately after updating.
- **VIsta assisted** prepares a new folder, offers a [personal data review](https://github.com/DeadshotOMEGA/GTA-VIsta/blob/49d26447e87db59f2539a428a1202c423e60d4eb/docs/preview-23-data.png) and keeps the old copy for rollback. **Start alongside game** is off by default for each game.
- **Frameworks** separates current files from [last launch evidence](https://github.com/DeadshotOMEGA/GTA-VIsta/blob/49d26447e87db59f2539a428a1202c423e60d4eb/docs/preview-23-double.png). If a removed duplicate returns, VIsta asks you to review it again.
- **Author** sorting now uses the author displayed on the library card, including optional PortWatch information.

## [Recovery and setup in Preview 22](https://github.com/DeadshotOMEGA/GTA-VIsta/blob/49d26447e87db59f2539a428a1202c423e60d4eb/docs/preview-22.md)

If Americas Launcher moved VODKA, keep the previous runner in VIsta. In **Settings**, select the new runner and [compare installations](https://github.com/DeadshotOMEGA/GTA-VIsta/blob/49d26447e87db59f2539a428a1202c423e60d4eb/docs/preview-22-compare.png). Reinstall missing loaders and mods manually, then rescan. Review exact matches to restore project links. VIsta keeps each runner’s files and history separate.

- [Game locations](https://github.com/DeadshotOMEGA/GTA-VIsta/blob/49d26447e87db59f2539a428a1202c423e60d4eb/docs/preview-22-locations.png) separates the launcher, runner, game, saves and loader folders. Confirm the executable before using **Open Launcher**. **Play** still follows the runner’s launch rules.
- Paste a [PortWatch listing](https://github.com/DeadshotOMEGA/GTA-VIsta/blob/49d26447e87db59f2539a428a1202c423e60d4eb/docs/preview-22-portwatch.png) into **Add Source** or a project drawer. Confirm the repository before linking. The mod author’s source supplies downloads.
- **Frameworks** identifies matching bundled runtimes. [Installation review](https://github.com/DeadshotOMEGA/GTA-VIsta/blob/49d26447e87db59f2539a428a1202c423e60d4eb/docs/preview-22-review.png) distinguishes new duplicate plugins from existing copies. Project-link repairs need your approval.
- **Settings → Storage → Applications** selects the parent folder for future permanent copies. Changing it leaves existing copies in place.

## [Mod Library and shared inventory](https://github.com/DeadshotOMEGA/GTA-VIsta/blob/49d26447e87db59f2539a428a1202c423e60d4eb/docs/preview-21.md)

Open **[Mod Library](https://github.com/DeadshotOMEGA/GTA-VIsta/blob/49d26447e87db59f2539a428a1202c423e60d4eb/docs/preview-21-library.png)** to browse your projects. Choose a sort order or collapse the sidebar next to the logo. VIsta remembers both choices. Click a card to open the [project drawer](https://github.com/DeadshotOMEGA/GTA-VIsta/blob/49d26447e87db59f2539a428a1202c423e60d4eb/docs/preview-29-overview.png), expand it for long guides, or press Escape to return to the grid. Choosing an older release affects only the drawer. The card keeps targeting the latest release.

- **Download** saves the release. To keep it zipped, turn off **Automatically stage after downloading** in **Settings → Storage**. The default is on.
- **Stage** prepares a saved file offline. Checkmarks apply to the matching release and asset. If the archive is missing but its staged files are intact, you can still follow the guide.
- **Install**, **Reinstall**, **Update**, **Downgrade** or **Review** opens the [manual guide](https://github.com/DeadshotOMEGA/GTA-VIsta/blob/49d26447e87db59f2539a428a1202c423e60d4eb/docs/preview-29-guide.png). Check the selected release, the author’s instructions and any loader warnings before you start tracking and run the installer or copy files yourself.

Open **Installations** for grouped projects and history, **[Mod Files](https://github.com/DeadshotOMEGA/GTA-VIsta/blob/49d26447e87db59f2539a428a1202c423e60d4eb/docs/preview-21-files.png)** for individual files and loader paths, and **Frameworks** for requirements and conflicts. Mod Lists is hidden pending review. Existing lists are preserved and list links are ignored.

### Reviewing duplicate plugins

Choose **[Review conflict](https://github.com/DeadshotOMEGA/GTA-VIsta/blob/49d26447e87db59f2539a428a1202c423e60d4eb/docs/preview-21-compare.png)** to compare the paths, loaders, versions and SHA-256 hashes. **Keep both** saves a decision for the current game. Reopen it under **Reviewed conflicts** in Frameworks. A change to a file, path or loader makes the old decision inapplicable.

When VIsta can identify a redundant copy, close the game and confirm **Disable duplicate** to rename that one file with an `.off` suffix. Use its switch in **Mod Files** to restore it. Ambiguous matches and unsupported paths stay read-only in conflict review. **Eligible** describes what a loader could run. **Check incomplete** means VIsta could not inspect everything.

### Library filters

Mod Library filters mods by their local status. The counts follow your search, including custom names. Choose **All** to see every matching card or **Clear filters** to reset the search and status after an empty result.

| Filter | What VIsta found |
| --- | --- |
| Source only | The mod is in the catalog and VIsta found no download, staged files or confirmed installation for the selected game. |
| Downloaded | VIsta has a download and no version of the mod is staged or installed. |
| Staged | At least one version is staged and no version is installed. |
| Installed | The mod is installed, including installations whose version is unknown. |
| Up to date | The installed version matches the latest confirmed release. |
| Update available | A newer release is available, even if you already downloaded or staged it. |

If you stage one release and download another, the mod stays in **Staged** until you install it. The card shows the staged version alongside the latest release. Its buttons still target the latest release. Installed mods stay in **Installed** and can also appear in **Up to date** or **Update available**.

Before choosing a game, VIsta can check Downloads and Staging. If a local check fails, use **Try again**. VIsta keeps unconfirmed cards out of **Source only** until the check succeeds.

## Local names and artwork

Use the pencil on a [library card](https://github.com/DeadshotOMEGA/GTA-VIsta/blob/49d26447e87db59f2539a428a1202c423e60d4eb/docs/preview-21-library.png) or **Rename** in the drawer to give it a local display name. For example, rename `gta6-real-car-logos` to **Real Car Logos**. Search finds either name. Installations shows the new name and artwork on the matching project or download. In file view, the filename remains visible. An ambiguous repository match or a filename suggestion alone won’t assign an alias.

Copy an image, open the project in Mod Library and choose **Paste image**. If automatic clipboard access is unavailable, press **Ctrl+V** in the open dialog. VIsta accepts PNG, JPEG and WebP images up to 32 MiB and 32 megapixels. In a web browser, choose **Copy image**.

- **Fill** covers the card. Drag or use the arrow keys to position the image and adjust the zoom.
- **Fit** keeps the whole image visible with a softened background.
- **Save image** stores the [preview](https://github.com/DeadshotOMEGA/GTA-VIsta/blob/49d26447e87db59f2539a428a1202c423e60d4eb/docs/preview-19-crop.png) as a 1075 × 500 JPEG. **Reset image** restores the original cover or letter. **Rename → Reset name** restores the catalog name independently.

The display name and finished cover stay on this PC under `%LOCALAPPDATA%\GTAVista\appearance` (or the configured VIsta home). They follow the catalog key across refreshes and versions. VIsta leaves repository links, filenames, staging folders and installation records alone. The screenshots use example data.

## Approval for large files

When any file in a download is larger than **250 MiB**, VIsta asks once per staging attempt. The [size prompt](https://github.com/DeadshotOMEGA/GTA-VIsta/blob/49d26447e87db59f2539a428a1202c423e60d4eb/docs/preview-18-staging.png) shows the largest file, the number over the threshold and total unpacked space. This works for any supported file type, including asset packs like `logos.pak` in Real Car Logos v1.9.

- **Stage once** rechecks the download and extracts it into a fresh folder. Approval expires after this attempt. VIsta runs no files during staging.
- **Keep download** or Escape keeps the ZIP available for **Installations → Retry staging**. A retry asks again. An existing staged copy stays available if you decline to restage it. Opening an intact staged package does not trigger another prompt.

The total extraction limit is 1 GiB per package. The 300 MiB download limit still applies to other formats, the automatic installation library and framework releases. Approval cannot bypass unsafe-path, link, entry-count or excessive-expansion checks. The automatic installation library retains its 250 MiB per-file limit.

For Real Car Logos v1.9 the guide identifies `Installer.bat` as the preferred installer. The French uninstaller `Desinstaller.bat` stays in the extracted folder and is excluded from installer choices.

## Installation tracking

**Installations → Installation history → Detected installations** shows what VIsta recognizes on disk. Use **Rescan files** to check again. Open a finding to review its version, installer, date when available, and matching files. VIsta asks before saving history or changing links.

To follow a new install, select **Track installation** on a staged mod in Mod Library or Installations, or choose **Installations → Track manual installation**. Start tracking first. Run the installer yourself or copy the files, wait for it to finish, then choose **Finish and review**. Review the selected files before saving. The separately verified VISE command in Frameworks also offers a review after it closes.

[Read the installation tracking guide](docs/installation-tracking.md) · [Review a tracked install](https://github.com/DeadshotOMEGA/GTA-VIsta/blob/49d26447e87db59f2539a428a1202c423e60d4eb/docs/preview-16-review.png) · [View saved history](https://github.com/DeadshotOMEGA/GTA-VIsta/blob/49d26447e87db59f2539a428a1202c423e60d4eb/docs/preview-16-history.png)

![Installations while tracking a manual installation, using sample data](https://raw.githubusercontent.com/DeadshotOMEGA/GTA-VIsta/49d26447e87db59f2539a428a1202c423e60d4eb/docs/preview-16-watch.png)

## Staging and installation guides

![Preview 29 update guide with example data](https://raw.githubusercontent.com/DeadshotOMEGA/GTA-VIsta/49d26447e87db59f2539a428a1202c423e60d4eb/docs/preview-29-guide.png)

**Mod Library** inspects the contents of intact packages tracked in Staging. The drawer shows a likely installer, loose mod files or a request to review an ambiguous layout. Open **Package contents** for the layout. Check inline warnings for inactive loaders, folder mismatches or potential duplicates. A path describes the extracted layout. Check the author's directions before copying files. VIsta never runs a file from this guide.

The inspection uses local filenames and recognized plugin interfaces, skips common runtime and vendor folders, and reports partial scans. It applies to packages with a VIsta download record. To check a ZIP saved outside VIsta, choose **Import ZIP** on the matching release. Turning back to Mod Library, refocusing the app or refreshing the catalog checks staging again.

**Repository instructions** checks packaged guidance and release notes first. After a download or stage, VIsta can check the linked GitHub or GTA Hub README in the background when the local directions are incomplete. **Get instructions** or **Check README** uses the same 24-hour cache. The default branch may describe a different release. Check the original project page when instructions differ.

[See a staged installer](https://github.com/DeadshotOMEGA/GTA-VIsta/blob/49d26447e87db59f2539a428a1202c423e60d4eb/docs/preview-15-guide.png) · [See loose files](https://github.com/DeadshotOMEGA/GTA-VIsta/blob/49d26447e87db59f2539a428a1202c423e60d4eb/docs/preview-15-manual.png) (sample data)

**Frameworks** checks UiKit separately from Wardrobe Studio. It recognizes the reviewed UiKit 1.1.2 DLL by its SHA-256 hash and can use a current, unambiguous UiKit runtime log for other builds. Without reliable evidence, the minimum version remains unconfirmed. **Installations** keeps the package release on the project and shows the component version on the file row.

## Editing a project

In **Installations**, the main project card now shows the installed version and install method. For example, a matching Wardrobe Studio setup record can identify `install.bat` and all four files, including `UiKit.dll`. Frameworks still checks UiKit separately. A downloaded or staged installer alone cannot tell VIsta what you ran.

Open **Edit project**, check the listed files and choose a repository, installed version and install method. **Review project → Save project** saves one record for the active game. **Mod Library** uses that version for update comparisons. **Reset project** restores the individual links and detected information. To make an exception for one file, expand the card and choose **Edit file**.

A missing or replaced file stops VIsta from applying the shared settings. If an installer record confirms the new files, you can review them together after a rescan. Saving checks each listed file again. No installer runs and no game files change.

[See project cards](https://github.com/DeadshotOMEGA/GTA-VIsta/blob/49d26447e87db59f2539a428a1202c423e60d4eb/docs/preview-14-project.png) · [See the project editor](https://github.com/DeadshotOMEGA/GTA-VIsta/blob/49d26447e87db59f2539a428a1202c423e60d4eb/docs/preview-14-editor.png) (sample data)

## Grouping installed files

**Installations** groups files from the same project by default. Select the file count to expand a card, or search for a filename to show it within the project. Turn off **Group by project** to see the original individual cards. **Mod Files** always shows individual files.

VIsta uses confirmed links, matching local installer records and known framework components or companion files. To group other files, link each to the same repository. A project and its configured fallback count as one. A shared dependency only joins a project when VIsta has evidence for that association. Unreadable files and unrecognized replacements remain separate for review.

An expanded card shows each file's location, enabled state, dependencies and link controls. An internal file version can differ from a release tag. VIsta keeps it on the file row and avoids recommending an upgrade when installed releases disagree. Turning grouping on or off only changes the view.

## Linking projects from added sources

In **Installations**, open **Link project**, **Review** or **Edit link** on an installed file. Choose **Added sources** and filter by project, author or site. Click a repository or press Enter when one result remains. Check the URL, installed version and installer, then choose **Review link → Save link**. [See the picker with sample projects](https://github.com/DeadshotOMEGA/GTA-VIsta/blob/49d26447e87db59f2539a428a1202c423e60d4eb/docs/preview-12-link-sources.png).

The picker reads your saved GitHub and GTA Hub repositories locally, even before their first successful refresh. Disabled repositories stay disabled. For an enabled custom registry, the picker lists supported project links from its cached catalog. Selecting a project preserves the installed version and applies any configured installer link. Saving a link leaves the mod files in place.

## Comparing releases

**Mod Library** shows the latest available release on each card. Compare it with the installed, staged or downloaded version. **Unknown** means VIsta found an installation but could not determine the version. You can record that version in **Installations**.

Choose **Update available** to see mods with a newer release, including updates already downloaded or staged. **Download** saves the files for manual installation. **Open staging folder** opens the extracted files for an update you already staged. Neither action replaces installed mods.

VIsta skips upgrade suggestions for pinned mods, conflicting game builds and versions it cannot reliably compare. **Last known** indicates a cached release from a stale source. Refresh the source to check for changes.

## Source refreshes and API usage

Mod Library opens from saved data and checks only missing or expired sources in the background. Add or enable a repository to check that project alone. Choose **Settings → Sources** to refresh one project, or use the refresh button in **Mod Library** to check releases across enabled sources.

**Settings → API Usage** shows the last reported GitHub Core, GitHub Search and GTA Hub limits. When a provider pauses requests, open **View API Usage** to see the retry time and pending checks. Existing links stay saved. VIsta never repeats a search, download or installation on a timer. See [how source checks work](https://github.com/DeadshotOMEGA/GTA-VIsta/blob/49d26447e87db59f2539a428a1202c423e60d4eb/docs/source-refresh.md) for recovery steps, cache lifetimes and troubleshooting.

## Getting started

Mod Library opens without a game. The [official registry](https://github.com/DeadshotOMEGA/GTA-VIsta-registry) starts with seven build definitions and zero listed mods. Use **Add Source** for a GitHub or GTA Hub project page, or a catalog’s HTTPS `index.json` address. GTA VIsta follows the project’s releases. Open the drawer to inspect the author, repository and release. Settings shows the verification status of the signed official catalog.

GTA Hub links saved in Preview 2 work without re-adding them. For [Homestead](https://git.gtahub.st/seven/homestead), GTA VIsta selects the Windows mod ZIP, skips PengVIn builds and keeps the companion `Homestead` folder beside `homestead.dll`. Adding a source leaves existing mod files in place.

Use **Add Game** to choose a supported build. If you use aVIary too, keep the game and mods directories separate. GTA VIsta reads the default aVIary configuration to detect conflicts. It cannot discover custom portable profiles. No settings or mod ownership are migrated. GTA VIsta keeps its own state in `%LOCALAPPDATA%\GTAVista`.

- **Frameworks** shows the selected game's environment, runtimes, dependency tree and compatibility issues. Its sidebar count includes warnings and errors. Select an issue to see the affected framework or open the file in Installations.
- **Installations** matches existing files to a GitHub or GTA Hub project. It suggests links from enabled sources, local manifests, checksums and project links in a companion README. Use **Added sources** to select a saved project, paste a URL, or choose **Find a project** to send an editable search term to the selected site. **Check project** and **Check releases** request release metadata on demand.
- **Mod Files** shows DLL, ASI and Luau paths, including nested ScriptHookVI plugins. Additional loader directories are scanned read-only. Only supported files have switches. Script libraries and examples stay out of active counts.
- **Settings** manages builds, sources, [API usage and refreshes](https://github.com/DeadshotOMEGA/GTA-VIsta/blob/49d26447e87db59f2539a428a1202c423e60d4eb/docs/source-refresh.md), theme and storage. Americas Launcher integration reads its settings only.

For VODKA, use **Add Game → Import from Americas Launcher** to review paths before saving. VIsta recognizes a matching standalone release under `%LOCALAPPDATA%\vodka`, configured runner directories and the older `%LOCALAPPDATA%\AmericasLauncher\sources\vodka\target\release` layout. An explicit `LARP_MODS_DIR` redirects mods. VISE plugins and scripts default to folders beside the selected runner. Check any redirects in **Settings → Game locations**.

Importing registers the game and leaves existing files in place. If you change the mods folder later, remove managed mods and finish any pending recovery in the old folder before reimporting.

### Checking frameworks and dependencies

Select **Frameworks** between **Mod Library** and **Installations** in the sidebar. Library cards flag blockers. Open a project for the full requirements. In Installations, expand **Dependencies** to see providers, minimum versions, optional features and detection evidence. In Mod Files, select the framework name beside a file to inspect its provider.

Frameworks scans the selected game locally. It inspects files, PE imports and exports, installation manifests, saved matches and supported runtime logs without loading mod code. **Detected** means there is local evidence. **Loaded** refers to the last recorded session. Choose **View logs** to filter the available entries by source, text or severity. After a manual update, launch the game yourself and choose **Rescan frameworks** to get fresh evidence.

For example, a verified VISE ViceHook bridge can satisfy a ViceHook dependency. The tree shows which provider each mod uses. Kerosene can use the bridge and supply its own menu. A satisfied requirement alone cannot guarantee that a mod works with every game build. Review warnings and unknown versions separately.

The bundled [signed compatibility rules](docs/framework-rules.md) work offline. **Check for updates** requests framework release metadata. **Check requirements** reads the linked project's README for possible framework mentions. Both use local caches. The project guide also shares the README cache. Documentation hints cannot replace signed rules. Normal Mod Library catalog refreshes still follow the configured sources.

For supported projects, **Download** saves a matching runner package with a published SHA-256 to Downloads and stages it for inspection when automatic staging is on. Review the author's instructions before installing it yourself. A bridge bundled with VISE points to the VISE package. The scan and download actions leave installed files, versions and toggle states alone.

### Identifying the loader

For [VODKA](https://github.com/skuza-oss/vodka#mods), the native loader is built into the runner. Its card displays the runner release, the configured folder and the number of enabled top-level DLLs. If a matching Americas Launcher log is available, **Show details** lists current DLL paths that recorded a successful load. A load in an earlier session cannot establish that a mod is working now.

The standalone **ScriptHook VI** card looks for `ScriptHookVI.dll` and reads `shvi/shvi.log` in the configured mods folder. VIsta checks that the startup record names the selected runner and that the DLL and executable have not changed since the recorded run. **Last logged ABI** identifies the plugin interface. The release number stays separate. Use **View in Installations** to link the DLL or record a release you can verify. Current files under `shvi/plugins` that match the logged plugin starts are listed on the card and searchable by name.

The **VISE ScriptHook VI bridge** is part of VISE. For a matching 0.9.1 bundle the card shows the [documented plugin interface range](https://github.com/letilav0/VISE/blob/v0.9.1/docs/compat-layer.md). Bridge support alone does not establish which host a plugin used.

### Using a saved framework release

Frameworks checks VIsta’s local download records against the project, exact release and game variant. **Downloaded** means you can choose **Stage files**. **Staged** gives you the installer or staging folder. A different release stays available to download. The installed version comes from the game scan. Bundled components identify the VISE release separately from their own version.

For an unpacked VISE runner without a download record, place the original `VISE-Runner-Bundle-<version>-windows-x64` folder directly inside Staging. Keep its manifest and payload together. Choose **Rescan frameworks**. Under **Show details**, review file names, open saved folders or create a fresh copy from a tracked ZIP. This checks the archive digest and preserves the previous staging folder.

On Windows, **Run Install-VISE.cmd** is available for verified VISE 0.9.0, 0.9.1 and 0.9.5 Windows x64 bundles. Close the game first. Confirm the path in VIsta’s Windows prompt, select the intended game in VISE and review each installer question. VIsta checks all bundle files against the pinned release before starting the interactive command. VISE may move eligible VODKA `.asi` files and companion data from `mods` to `plugins` and park an older external ViceHook DLL. The installer controls these changes. VIsta never supplies silent install or migration options.

Keep VIsta open. When the installer closes, VIsta rescans the selected game and shows its detected VISE version, the process exit code and confirmed top-level ASI moves. Confirmation requires a matching file name and SHA-256, a new destination and a removed source. Review any project links in Installations after a move. Running the installer separately still works. A rescan can show current files, but VIsta cannot reconstruct the earlier moves.

### VISE diagnostics and Luau scripts

On game build `1.0.2.1` with VISE `0.9.0` or `0.9.1`, open **Frameworks → Diagnostics → Run diagnostics**. The totals come from VISE Doctor. VIsta groups repeated log messages, checks the installation manifest independently and distinguishes review items from confirmed issues. The latest game log may describe an older setup.

In **Installations**, choose **Validate script** for one enabled, top-level Luau script or **Validate all scripts** for the active game. Expand a result for its line, evidence and suggested next step. These static checks cannot establish in-game behavior. They never execute the Luau scripts.

Both checks run on demand, offline, with VIsta’s own verified Python runtime, tools and SDK. They read the selected game without repairing it or running tools from its folder. Results are cached per game in `%LOCALAPPDATA%\GTAVista\diagnostics`. Source excerpts come from the current file. Changed inputs mark old results outdated. Run the check again to refresh them.

### Linking a manual installation

For Homestead, select **Installations → Homestead → Review**. Check the [mod project](https://git.gtahub.st/seven/homestead) and the separate [installer releases](https://git.gtahub.st/seven/homestead-installer/releases). Choose how you installed it, then select **Review link → Save link**. The local version comes from the companion `Homestead/MANIFEST.txt` when its hash matches the installed DLL. The latest mod release and the installer have separate version numbers.

Confirmed links are stored in `%LOCALAPPDATA%\GTAVista\matches\<game-id>.json`, keyed by relative file path and checked against the file’s SHA-256. Linking and unlinking leave the game files and the public registry alone. The **Installer** button opens the author’s releases page in your browser. GTA VIsta does not run installers or batch files from Installations. After installing a release yourself, choose **Rescan files** and review changed files. Enter the installed version manually if no matching manifest or release hash is available.

### Linking mod repositories

Open **Repositories** on an installation card, in the project drawer, or beside its project in **Settings → Mod sources**. The project is the primary repository. You can give it a fallback for the same mod and a separate installer link. **Check** reads the latest release from one repository at a time. **Releases** opens that repository in your browser. Clear either optional field and save to disable it.

Homestead uses [seven/homestead](https://git.gtahub.st/seven/homestead) as its primary, the [GitHub mirror listed by the author](https://git.gtahub.st/seven/homestead-installer/src/branch/main/src/feed.rs) as its fallback, and [seven/homestead-installer](https://git.gtahub.st/seven/homestead-installer/releases) for manual installation. The mirror may be unavailable. These defaults work with existing Homestead links. Saving an override writes `repository_links` to the local profile’s `config.json` and adds no Mod Library subscriptions.

When a selected release fails to download because of a connection problem or a missing asset, VIsta can retry from the fallback. It requires the same published tag and filename, a matching known size, and a SHA-256 from the primary project. VIsta can use the release digest, the original release’s `SHA256SUMS.txt`, or Homestead’s matching Windows update manifest. It rejects unverified alternate files and records the actual download source on successful fallback. It never substitutes a newer release or uses an installer as a backup mod.

### Downloading and staging

1. In **Settings → Storage**, choose separate **Downloads** and **Staging** folders. They default to `%LOCALAPPDATA%\GTAVista\downloads` and `%LOCALAPPDATA%\GTAVista\staging`. Changing either setting only affects future files. **Clean cache** leaves both folders alone.
2. Choose **Download** in Mod Library, or open a mod to choose a release first. Each download has its own subfolder. VIsta checks the size and SHA-256 when supplied and records the actual digest. For an existing archive, use **Import ZIP** directly or after a failed download. For other supported release files, **Choose local download** is available after certain download errors.
3. **Downloaded** means the original was saved. When staging, VIsta extracts ZIP, 7z, single-volume unencrypted RAR, TAR, TAR.GZ and TGZ files, or copies a loose DLL, ASI, Luau, EXE, MSI, BAT or CMD file. **Staged** means those files are ready to inspect. If extraction fails, open the download details and retry staging after correcting the problem.
4. In **Installations → Downloads**, review the saved version, likely installation method and file names. Open **Staging** to follow the author’s instructions. Installer detection is a suggestion based on file types. Neither downloading nor staging launches code or places files in your game. Staging a newer version leaves the installed version unchanged.
5. After installing manually, use **Rescan files**. VIsta checks local manifests and compares installed files with the names and hashes recorded during staging. If the installed version is unknown, use **Set installed version**. For external installers that leave no recognizable file, you can record a version on the downloaded mod’s card for the active game. **Edit installed version → Clear version** removes that manual record.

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
node scripts/prepare-diagnostics.mjs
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

The first preparation downloads the pinned Windows Python distribution and VISE resources and checks their SHA-256 digests. Later builds can reuse the verified resources. Players do not need a system Python installation.

To build Windows release packages locally, run these commands from the repository root after installing dependencies.

```powershell
Set-Location app
npm.cmd run package:windows
Set-Location ..
```

The executable and bundled resources are in `target/release/` by default. The installer, portable ZIP and SHA-256 checksums are written to `dist/` at the repository root. The installer uses the current Windows account and is unsigned. The catalog signing key is separate from application signing and is never needed to build the app.

### Publishing on GitHub

Keep the app version in `Cargo.toml`, `Cargo.lock`, `app/package.json` and `app/package-lock.json` in sync using `MAJOR.MINOR.PATCH`. After the version commit lands on `main`, tag that commit with the matching version, such as `v0.2.0`, and push the tag to `origin`.

The **Windows release** workflow builds the x64 installer and portable ZIP, checks their contents, and tests the installer on Windows before publishing the assets and SHA-256 checksums to GitHub Releases. A manual run builds the same artifacts for inspection. A future in-app updater will also need signed update packages and a release manifest.

Run `node scripts/test-preview-network.mjs` after the frontend build for 159 offline UI checks using Microsoft Edge. Use `--project-details` for 12 drawer scenarios, `--key-bindings` for 30 keyboard checks, `--import-zip` for six ZIP import and size-limit checks, `--portable` for 10 Preview 23 checks, `--recovery` for 11 Preview 22 checks, `--library` for 17 navigation, layout and action checks, `--inventory` for nine loader and conflict checks, `--appearance` for six rename and clipboard image checks, `--large-stage` for the eight large-file checks, `--tracking` for the installation and history checks, `--discover` for the seven Mod Library status, filter and recovery checks, `--guides` to include five more installation guide scenarios, `--link-only` for the four project picker checks, `--groups` for the four project grouping checks or `--project-only` for the six shared project checks. Add `--screenshots` to save simulated tracking, custom cover, Mod Library, source, project linking, grouping, API Usage and recovery examples to `dist/`. The checks use a temporary browser profile and a simulated desktop connection.

With 7-Zip installed, run `node scripts/test-preview-resources.mjs` from the repository root after packaging. It compares both payloads and exercises the offline tools without installing the app. For portable testing, extract the whole ZIP and keep the `diagnostics` directory beside `gtavista.exe`. Both builds use WebView2 and share the current user’s VIsta profile.

Run `node scripts/notices.mjs` from the root after dependency changes. Review upstream changes on a separate branch before merging. Preserve local storage, signing, update and protocol settings when integrating upstream fixes.

## Credits

Based on [CrumbleCode/aVIary v0.1.9](https://github.com/CrumbleCode/aVIary/tree/663fe343a5d482c2594e2d818fec9162c1e16b68), copyright (c) 2026 CrumbleCode, under the [MIT license](LICENSE). See [third-party notices](THIRD-PARTY-NOTICES.txt) for dependencies. Individual mods retain their authors' licenses.

Independent community project with no affiliation to Rockstar Games or Take-Two Interactive. Contains no game files. Retail GTA VI compatibility has not been verified.
