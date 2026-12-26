# GTA VIsta Preview 23 · Portable apps and game plugins

**Windows x64 · 0.1.0-preview.23** · [Mod Library](preview-21.md) · [Moving to a new runner](preview-22.md) · [Implementation plan](preview-23-plan.md)

If you already have LootGoblin Tracker, **link the permanent folder you use today**. You can then check the tracker, its plugins and the last game launch independently. Updating the tracker can leave a different version of the ASI in the game.

## Try this build

Close older VIsta windows. Start `target\preview-23\release\gtavista.exe` with its diagnostics folder and license files beside it. Alternatively, extract the **entire** portable ZIP from `target\preview-23\packages` into a new folder. The executable and optional installer are unsigned. The portable and installed builds normally use the same VIsta profile.

The screenshots in this guide use sample profiles and versions. For local checks and package hashes see `target\preview-23\verification.md`.

## Link an existing app

1. Open its repository project in **Mod Library**. Under **Installation type**, choose **Portable application with game plugins** for LootGoblin. Choose **Portable application** for a standalone tool. You can reset a suggestion to **Automatic detection** before linking.
2. Choose **Link existing folder** and select the permanent folder containing the program and its support files. Use a folder separate from Downloads, Staging, the game, the launcher and saves. For an app still in Staging, use the preparation steps below.
3. Select the launcher, for example `LootGoblinTracker.exe`. Check the working folder inside the app. By default VIsta uses the EXE's directory. Review the version, path and SHA-256, check the acknowledgement and select **Confirm link**. The folder stays in place. A changed folder or a review older than 15 minutes needs a fresh inspection.
4. Choose **Application managed** to use LootGoblin’s own updater. Open **Executable and version evidence** to check the source. For a missing or incorrect version, expand **Confirm executable or edit version**. Clearing the manual field restores automatic detection.
5. Choose **Launch** when ready. If the window is closed but the app is **Running**, check the system tray. Close the app fully before switching copies. For a moved folder, choose **Locate again**. If the EXE changed, verify the update before confirming the new copy.

[See the project drawer](preview-23-app.png) · [See Installations shortcuts](preview-23-manage.png)

VIsta reads an unambiguous `APP_VERSION` declaration from `server/index.js` as text. A matching release receipt can supply the version when the declaration is absent. A changed EXE, version file or plugin bundle makes earlier manual corrections subject to review. The plugin and runtime versions still need their own evidence.

## Use one app with multiple games

The active app and update owner are shared for the project. The plugin files and launch preference belong to each game. To use the same tracker after Americas Launcher relocates VODKA, keep the old profile, select the new runner and choose **Use with this game**. [Compare installations](preview-22.md) and reinstall missing game files manually. Review any proposed link repairs.

**Start alongside game** is off by default. It applies only after VIsta successfully submits ordinary **Play** for that game. Opening the launcher, launching externally, using safe mode, choosing **Play without mods** or a failed handoff skips automatic start. A successful handoff alone cannot confirm that the game ran.

Use **Detach this game** to remove one association. After detaching all games you can **Unlink application**. The app folders, game files and installation history stay in place.

## Prepare a new copy or an update

| Update owner | What to do |
| --- | --- |
| **Application managed** | Use the app's built-in updater, return to VIsta and rescan. Check the game plugins afterwards. |
| **VIsta assisted** | Use the separate-copy workflow below. VIsta keeps the previous folder for recovery. |
| **Manual** | Update or replace your own folder, then rescan or locate the new copy. |

Changing the owner in VIsta leaves the app's own updater settings alone. Avoid running both update methods at the same time.

1. Pick a permanent **Applications** location under **Settings → Storage**. Moving this preference affects future copies. Existing ones stay where they are.
2. In the project drawer, choose the complete release asset. **Download** and **Stage** it. The library card continues to target the latest release when you select an older one in the drawer.
3. Close the game, app and tray process. For an existing copy, choose **VIsta assisted**. Select **Set up from Staging**. Check the EXE, destination, available space and plugin comparison. If an older stage cannot be checked against its retained archive, obtain a fresh copy and stage it again.
4. In [Personal data](preview-23-data.png), select only the settings, profiles, calibration or progress files you recognize. **Replaces default** means the selected data will go into the new copy in place of its packaged default. Review other changes manually. The original keeps all its data.
5. Acknowledge the review and select **Prepare copy**. This preserves nested runtime, server and dashboard files. Select **Inspect folder** and then [Switch to this copy](preview-23-switch.png) when ready. The switch affects all linked games. External shortcuts still point at their original locations.

If interrupted, reopen the drawer. A completed copy can resume review. For an incomplete or altered copy choose **Keep previous copy** or **Cancel setup**, then prepare again. The unfinished folder stays on disk. To undo a completed switch, first compare any newer progress with **Recovery copy → Open previous folder**, then confirm **Roll back**. Rollback changes the selected program only. It leaves game plugins and personal data in their respective folders.

## Check LootGoblin’s plugins

Open **Game plugins → Check game plugins**. [This example](preview-23-plugins.png) shows a different ASI with a matching companion script and runtime.

| Result | Meaning |
| --- | --- |
| **Matches bundle** | The active game file matches the app's copy byte for byte. Several app releases can share the same file. |
| **Different · review** | The bytes differ. Check the installed version and destination before deciding whether to replace it. |
| **Missing** or **Inactive** | Check the selected runner, loader and resolved folder. An existing file can be disabled or outside the active loader. |
| **Check incomplete** | The app, inventory or bundle cannot identify a unique match. Review the files manually. |

For the supported **VODKA** layout, look for the bundled `mods\ScriptHookVI.dll`, the nested `mods\shvi\plugins\auto_tracker.asi` and the companion `scripts\auto_tracker.luau`. Use the resolved paths shown by VIsta if folders were redirected. Check shared runtime users in **Frameworks** before changing a DLL. A second `plugins\auto_tracker.asi` may call for review.

A supported **LARPCity or VIctory** bridge can legitimately pair `plugins\LootGoblinScriptHookVI.asi` with `plugins\shvi\plugins\auto_tracker.asi`. Follow that runner’s layout. For an unfamiliar layout, confirm the host before removing anything.

To update the plugin, launch the tracker first, then choose **Track installation** in VIsta before using **Setup → Plugin** in LootGoblin. Finish tracking, review the changes and rescan. Approve history and project links only after checking the evidence. The app folder stays outside **Mod Files**.

## Understand the last launch

**Frameworks → On disk** reports the current scan. **Last launch** shows recognized startup evidence. Look in **View logs**, the project drawer or **Installations** for the same findings. For the strongest check, use normal **Play** from VIsta, leave VIsta open through startup and rescan after returning.

- [Loaded twice](preview-23-double.png) requires successful starts of identical plugin bytes through two loaders in one observed run. A mapped file, two disk copies, a repeated line or a port warning alone is insufficient.
- **Awaiting next launch** means the current evidence cannot establish a session. External launches, missing or rotated logs, ambiguous runner paths and changes to files can leave only individual log messages. **Previous launch** preserves earlier evidence.
- A port error such as UDP 8767 warrants checking other copies and port use. A nearby-object warning warrants checking the host and runtime. Missing modules or initialization failures point to dependency review. Repeated crashes require attributed reports in separate launches. GameInput recovery supersedes an earlier unavailable message and cannot identify Kerosene as the cause.
- **Keep both** remembers the exact pair for this game. A complete scan after removal clears the disk conflict. If the same extra copy returns, VIsta asks again. A [later launch with only the intended start](preview-23-clean.png) leaves the older double start under **Previous launch**.

The launch check observes a bounded startup window and retains up to five recent summaries per game. It cannot verify activity beyond that window or establish gameplay compatibility. The screenshots and automated checks use synthetic data.
