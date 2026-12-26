# GTA VIsta Preview 21

Windows x64 · 0.1.0-preview.21 · Local testing

![Nine projects in Mod Library using sample data](preview-21-library.png)

## Try it

1. Close any older VIsta window. Run `target/preview-21/release/gtavista.exe` with its adjacent resources, or extract the entire portable ZIP to a separate folder. Both use the current Windows account's existing VIsta profile. A portable ZIP does not isolate preferences or history.
2. Open **Mod Library**. Its 14 sort options start with **Name A–Z**. Try a search, set a filter and open a project. Collapse the sidebar with the button next to the logo. The [docked drawer](preview-21-drawer.png) leaves two or more card columns visible. In a [narrow window](preview-21-overlay-nl.png) it overlays the grid. Expand it for long instructions. Press Escape to return to your previous position.
3. The card always targets the latest available release. Selecting an older release in the drawer only changes that drawer. Compare installed, downloaded and staged versions before choosing a step. A newer release with an older ZIP still needs a download. A different asset with the same version also needs a download.
4. **Automatically stage after downloading** is on by default. Turn it off in **Settings → Storage** to separate the steps. **Stage** uses the saved download offline. Declining the prompt for files over 250 MiB preserves the archive. Path, size, integrity and extraction checks still apply.
5. From a staged release, **Install**, **Reinstall** and **Update** open the [installation guide](preview-21-guide.png). Review destinations, installer hints and the author's instructions. Select **Track installation** before copying files or starting an installer yourself. Review the findings before saving history or changing any links. A download, staged folder or installer exit alone cannot establish success.

## Find a plugin or resolve a conflict

[Installations](preview-21-installations.png) groups a project's files. Use it to review links, installed versions and history. [Mod Files](preview-21-files.png) shows paths and loader eligibility, even before the first launch. Check **Frameworks** for dependencies and issues. A loader path can be known while the exact framework requirement remains unknown.

The [comparison](preview-21-compare.png) shows both locations, loaders, available versions and SHA-256 hashes. Different names with matching bytes and matching names with different bytes both warrant review. A companion Luau script has a separate role.

- **Keep both** records the decision for the selected game. Use [Reviewed conflicts](preview-21-reviewed.png) to bring the warning back. A change to the files, paths or loader configuration triggers another review.
- **Disable duplicate** is available for a confirmed, supported pair with a known preferred location. Close the game, check which path is marked as extra, then confirm. VIsta rechecks the game, loader settings and both files before renaming the extra copy with an `.off` suffix. Use the file's switch in **Mod Files** to restore it. Externally deleted copies disappear on rescan.
- If a check is incomplete, resolve the inaccessible or ambiguous path and rescan. Unlinked plugins can appear in Frameworks and Mod Files before there is enough evidence to associate them with a project.

See [framework rules](framework-rules.md), [installation tracking](installation-tracking.md) and [source refresh](source-refresh.md). Official catalog verification is in Settings. Mod Lists and incoming list links are hidden pending review. Existing list data is preserved.

## What was checked

The examples above use synthetic projects, game folders and offline browser fixtures. The 1340 × 1220 grid fits nine complete cards in both English and Dutch. The Preview 20 reference showed six. Drawer checks also cover 960 × 620, 1280 × 820 and 1920 × 1080, light and dark themes, keyboard focus, retained filters and independent scroll positions.

The Rust fixtures cover redirected folders, nested ScriptHookVI plugins, duplicate and renamed files, version conflicts, read failures, inactive loaders, existing deployments and tracking. They also exercise the running-game guard, changed files during review, restoring one file and preserving companion scripts. Frontend tests cover all sorts, release selection, asset identity, disabled actions, installations, component versions and suggested destinations.

Formatting, strict Clippy, lint, TypeScript, 310 Rust tests, 103 frontend tests and 90 offline Edge scenarios passed. Seven opt-in tests for live resources stayed ignored. Each package passed verification of 48 application files and the bundled diagnostic tools. See `target/preview-21/verification.md` for package hashes, signing status and limitations. The [roadmap](previews-21-23-plan.md) retains later preview work.

## Limits

- Detection describes files and eligibility. It cannot prove that a plugin ran correctly. No gameplay or live installation was used for verification.
- Only well-supported VODKA cases involving LootGoblin Tracker, Gloves or StashBag can offer a reversible duplicate disable. Other conflicts require manual review. The guide does not run arbitrary installers.
- Preview 21 leaves PortWatch, additional launcher and save settings, portable application updates and expanded session-log analysis for later previews. The local executable and installer are unsigned.
