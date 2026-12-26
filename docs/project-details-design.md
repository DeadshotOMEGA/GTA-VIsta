# Project Details redesign

**Approved design · 22 decisions across three rounds.** Implemented locally in [Preview 29](preview-29.md). The Preview 28 build remains available separately.

Project Details answers two questions for the player. The guide explains how to prepare the selected release. Current Installation shows what VIsta found in the selected game. Changing the release updates the guide while preserving the facts about the current installation. See the [glossary](../GLOSSARY.md) and the [README audit](project-details-readme-audit.md).

## Reading order

1. **Project header** with cover, title, appearance controls, author and description.
2. **Installed** and **Latest** badges, followed by the three release actions and their folder shortcuts.
3. **What's New** for an available update.
4. **Install & Update Guide** for the selected release, including dependencies.
5. **Current Installation** for the selected game's files, history and conflicts.
6. **Saved releases**, **Repository information** and **PortWatch**, initially collapsed.

## Navigation and display

Place a compact sticky navigation row directly below the drawer toolbar. Keep the drawer as one continuous page. Each shortcut scrolls to its heading, leaving that heading visible below the sticky controls. Preserve direct links to the guide, dependencies and conflicts. Reveal the target when it is collapsed.

| Shortcut | Destination |
| --- | --- |
| Overview | Project header, versions, actions and What's New |
| Guide | Install & Update Guide, including any author warning |
| Installation | Current Installation for the selected game |
| Source | Repository information and related links |

Initially show about **120 px** of What's New and **300 px** of Repository Instructions when open. Offer **Show more** only when content overflows. Expand in place and let **Show less** restore the preview. Use the drawer's scroll area throughout. Keep safety warnings and required acknowledgements visible outside clipped text. Satisfied dependencies use a compact summary.

Use VIsta's existing palette consistently. Pair each status with an icon and text so its meaning remains clear without colour.

| Colour | Meaning |
| --- | --- |
| Emerald | Installed, compatible or completed |
| Blue | Downloaded or included in the package |
| Purple | Staged or installer managed |
| Amber | Update available, review required or older release selected |
| Coral | Conflict, missing requirement or safety warning |
| Teal | Primary actions and active selections |
| Muted grey | Optional, unavailable or unknown |

## Header and release actions

- Place compact Rename, Paste Image and Reset Image icons on the right of the title row. Give each a tooltip and accessible name. Show Reset Image when a custom image exists.
- Replace the Versions box with badges. Remove the explanatory paragraph about Download and Stage. Retain the distinction between an unknown installed version, an absent installation and stale source data.
- Default to the latest release. When the player chooses an older one, add an amber **Selected** badge showing the target. Keep Installed and Latest accurate. The selection controls the whole drawer, including package actions, folder links, notes, guide and tracking. The Mod Library card continues to target the latest release.
- Keep **Download**, **Stage** and the contextual third action on one row. Place the smaller **Open download folder** and **Open staging folder** links below their respective buttons when those folders exist. Preserve [manual ZIP import](preview-24.md), staging checks and retry options.
- Keep the third action as a shortcut to the guide. Tracking remains a separate, explicit choice. See [installation tracking](installation-tracking.md).

| Installed state compared with selection | Third action | Guide action |
| --- | --- | --- |
| First installation | Install | Track Install |
| Same version | Reinstall | Track Reinstall |
| Selected release is newer | Update | Track Update |
| Selected release is older | Downgrade | Track Downgrade |
| Installed version unknown | Review | Track Installation |

Show a warning before a downgrade. Selecting a version alone changes no files.

## What's New

For an update, place the available release notes immediately below the action row and folder links. Show missed releases through the selected target in descending order. Expand the target release and collapse the earlier ones. For example, going from 1.0.5 to 1.0.8 shows 1.0.8 expanded and 1.0.7 and 1.0.6 collapsed when available. Keep release notes accessible in a collapsed section when up to date.

Start with known releases. The current feed requests 15 entries and can omit releases without a suitable asset. Label incomplete history and offer **Load older release notes** when the installed release falls outside the available history. Fetch additional history only on request. Leave versions with an uncertain order for review.

## Install & Update Guide

Open this section by default. Keep the following order.

1. Put the contextual **Track** button and the **Version** selector side by side.
2. Show the detected **Installation type** for the selected package. Identify installers, executable files, folders such as `mods`, `plugins` and `scripts`, loose files and accompanying folders. Keep a way to inspect the package contents. Remove the separate Installation Destinations list. Preserve actionable warnings inline, for example when a second loader could pick up a duplicate ASI.
3. Expand **Repository Instructions** when available. Distinguish installation from update directions and identify the source of each excerpt. Check automatically on first download or staging, respecting the existing cache and rate limits. Prefer instructions packaged with that release, then its release notes, then the repository README, then VIsta's guidance from the detected files.
4. Show **Dependencies** once, below the instructions. Collapse satisfied requirements and surface problems. Keep the dependency's own version separate from the project's version.

### Installation type and tracking

Detect the method separately for each staged package. Offer **Change** to correct it for that exact package, with an explicit option to apply the preference to future releases. Ask the player to choose when multiple installers are plausible. A correction leaves earlier installation records and existing portable application associations intact.

While tracking, replace the start control with the project name, change count, **Finish & Review** and **Cancel**. Keep these controls usable in both docked and modal drawers and keep the application-wide tracking banner. Include detected changes, dependency checks and new conflicts in the review before saving.

### Repository Instructions

Open the **Install** or **Update** directions appropriate to the selected release and let players switch between them. Preserve ordered steps, bullets, filenames and warning callouts. Identify each source. When sources disagree, make both available for comparison. Use the [README recognition rules](project-details-readme-audit.md#recommended-recognition-rules) to identify separate tasks across the whole document, including expandable HTML, image headings and inline update advice.

- **Runner and platform.** Prefer instructions for Windows and the selected runner, such as **Windows · VODKA**. Provide a dropdown for alternatives. Preserve distinctions between editions, loaders and installer or manual methods. Keep shared prerequisites and warnings visible across alternatives.
- **Starting version.** Compare the installed version with the author's stated conditions and highlight the applicable update path. Keep other paths accessible. When the installed version is unknown or no condition clearly matches, present every path with its original label. For example, Gloves and Too Much Baggage use different cutoffs for older versions.
- **Removal and migration.** Keep standalone removal instructions separate. Retain cleanup or backup steps that the author explicitly requires for a particular update path. Treat all instructions as guidance for the player. Reading them never executes a command or changes files.

Check staged documentation and available release notes locally first. Request project README information only when additional guidance is needed. Share the existing 24-hour README cache, request coalescing and provider cooldowns. Keep manual refresh available. A missing README, unavailable network or rate limit must leave Download, Stage and ZIP Import usable. See [source refresh](source-refresh.md) for the existing policies.

### Author safety warnings

When the author explicitly withdraws a release or advises against running its installer, display a prominent coral warning above the guide. Identify the affected release or installer when known and link to the source. This warning takes precedence over older staged instructions, even when the player arrives directly from the Update button. Preserve access to the original documentation.

Require acknowledgement before starting tracking for the affected installation. Acknowledgement records that the player has seen the warning. It makes no claim about the safety of the files. An ordinary antivirus disclaimer alone does not trigger this acknowledgement. The [Fishing Reimagined example](project-details-readme-audit.md#staged-documentation-spot-checks) illustrates the distinction.

### Dependency checks

Show the installed state and supplier independently. For example, **UiKit ≥ 1.1.0 · 1.1.2 installed · Wardrobe Studio installer**. Keep optionality visible even when an optional component is installed.

| Dependency label | Meaning |
| --- | --- |
| Installed | VIsta detected a compatible component. |
| Included | The selected package contains the component. |
| Installer managed | Evidence shows that the project's installer handles the component. |
| Needs verification | The component's presence or version is uncertain. |
| Update required | The installed component falls below the required version. |
| Missing | A required component needs a separate installation. |
| Optional | The component enables an extra feature. |

For example, Wardrobe Studio can supply UiKit. A confirmed installer-managed dependency can allow tracking to proceed even when that component is absent. Recheck it afterwards. Verify UiKit's version independently, even when a player manually edits the Wardrobe Studio version. See [framework rules](framework-rules.md).

Before tracking, compare identifiable bundled components with the installed copies. Warn if a package could downgrade a shared component. Include both versions and the other affected projects when known. Keep uncertain versions unconfirmed. Compare the actual files again after tracking.

### Portable applications

Adapt the guide for a portable application. Show status, application version, **Launch**, **Open folder**, the update method and **Start alongside game**. Preserve linking, confirmation of changed executables, assisted separate-copy updates, personal data review and rollback. See [portable app workflows](preview-23.md).

Only show **Game plugins** when applicable. Compare plugins separately for the selected game and offer **Check plugins** and **Track plugin installation**. An application update alone establishes no plugin or runtime version.

## Current Installation

Expand when installed. Show the recorded installation method, then the available installation or tracking time with an accurate label. Move **Tracking ended** and **Edit project** here. Keep **Installation history** accessible alongside the editor. Consolidate installation details, installed files and conflicts in this section.

Collapse the installed file list by default and show its count. Expand detected conflicts and preserve their review actions. Keep current files separate from the selected package's contents.

## Acceptance checks for implementation

Use isolated examples for the [README checks](project-details-readme-audit.md#suggested-acceptance-checks) and the scenarios below. Preserve existing detection, tracking and manual installation safeguards.

| Decisions | Scenario | Expected result |
| --- | --- | --- |
| 1, 7, 8 | Open an installed project with a duplicate plugin | The guide shows the destination warning inline. Current Installation exposes the conflict and keeps its file list collapsed. Dependencies appear once. |
| 2, 3, 4, 14 | Change the target release with an incomplete history | Badges, action labels, folder links and release notes follow the correct versions. The library card stays on latest. A downgrade warns and older notes load only on request. |
| 5, 12, 13 | Import a ZIP offline, then refresh instructions | Staging works offline. Available local steps appear immediately. A later check respects the cache and shows sources for conflicting instructions. |
| 6, 10, 11 | Prepare an installer that bundles a shared component | Show the installed version and supplier separately. Warn about a possible downgrade, identify affected projects when known and recheck files after tracking. |
| 9, 15, 16 | Correct an ambiguous package and track a portable app's plugin | The correction applies only to the chosen package unless explicitly extended. App and plugin versions remain independent. Tracking controls work in both drawer modes. |
| 17, 18 | Open a guide with Windows, Linux and multiple migration paths | Prefer the active runner and highlight the matching starting version. Preserve alternate instructions and show all paths when uncertain. |
| 19 | Compare explicit withdrawal advice with an ordinary antivirus disclaimer | Only the explicit warning requires acknowledgement. Both source documents remain readable, including through direct navigation. |
| 20, 21, 22 | Navigate a long project by mouse and keyboard in docked and modal layouts | All four shortcuts reach visible headings. Long text expands in place. Status icons and labels remain legible without relying on colour. |
