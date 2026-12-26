# Tracking installations in GTA VIsta

Preview 16 keeps a separate history for each configured game. Scanning reads the selected game's files. Only a confirmation creates a history entry or changes project links. History is a record of what you saw and approved. It cannot undo a mod installation.

## Check an existing installation

1. Select the correct game. Open **Installations** and choose **Rescan files**.
2. Open **Installation history → Detected installations**. Expand a result to check the evidence, the version, and the matching or missing files. On a project or framework card, use **Installation details** for a narrower view.
3. Select **Review installation** if you want to record it. Correct the version or method when necessary and check the files you want to include.

![Example of a detected Wardrobe Studio installation](https://raw.githubusercontent.com/DeadshotOMEGA/GTA-VIsta/49d26447e87db59f2539a428a1202c423e60d4eb/docs/preview-16-detected.png)

| Evidence | What VIsta can establish |
| --- | --- |
| Wardrobe Studio setup state | Compares the primary ASI and known setup entries with the installed files. Checks the supported setup recipe for a release and reads the installer time when present. A time with no time zone stays in the installer’s clock. |
| VISE installer and bundle manifests | Checks the installed core DLL and the bundle manifest against the installer’s hashes. Uses the bundle version and any recorded UTC install time. |
| Homestead manifest | Checks the DLL and documented companion files against the manifest. Uses its release tag. A missing installer time stays unknown. |
| VIsta package receipt | Requires an unambiguous filename, SHA-256, repository and release match. Download time and the latest published release do not establish when a mod was installed. |
| Runtime and configuration evidence | Recognized startup messages may help identify a currently present binary. Duplicate candidates and stale logs are excluded. An INI file, log, file timestamp or an arbitrary JSON file alone cannot verify a release or the installation date. |

**Verified** means installed files match the recognized local evidence. It says nothing about the safety or publisher of an installer. **Detected** indicates supporting evidence. **Unconfirmed** indicates gaps or conflicting information. User-supplied corrections are labeled **Manually recorded**. The app keeps component versions separate from project versions, so a Wardrobe Studio release does not become UiKit's version.

## Track a new installation or update

[See the installation guide in the project drawer](https://github.com/DeadshotOMEGA/GTA-VIsta/blob/49d26447e87db59f2539a428a1202c423e60d4eb/docs/preview-21-guide.png)

1. Close the game. Choose **Track installation** on a staged mod, or **Installations → Track manual installation** for files you obtained separately. Choose the project or an added source, check the expected version, and select the installation method.
2. Select **Start tracking**. The preparation dialog shows when VIsta checks your game, takes the first snapshot, and starts watching. Wait for **Ready to install**. VIsta opens the staged package and, for manual copying with a clear destination, the matching runner or loader folder. An installer opens only its staged folder. For mixed layouts, choose a folder after checking the installation instructions. If a folder fails to open, retry it or copy the path from the dialog.
3. Install one project at a time. Stay in VIsta or switch between pages. Wait for all installer windows and child processes to finish, then select **Finish and review**. The folder event count shows activity. The final comparison identifies files.
4. Check every group of changes. Filter by part of a path to find a specific file. Review the detected version and correct it when necessary. An expected version is a starting point, never proof of what the installer deployed.

![Sample review with changed plugin files, a shared DLL, a Wardrobe pack and a moved ASI](https://raw.githubusercontent.com/DeadshotOMEGA/GTA-VIsta/49d26447e87db59f2539a428a1202c423e60d4eb/docs/preview-16-review.png)

| Action | Effect |
| --- | --- |
| **Save installation** | Saves the approved files and installation details to local history. Leaves project links unchanged. |
| **Save and link project** | Also updates the group in Installations for eligible files. Shared files, moved plugins, unrelated projects and removed files cannot be claimed through this action. Unchanged group members keep their reviewed hashes. |
| **Review later** | Keeps the review in memory while you use other pages. Return to it from the banner. |
| **Discard** | Ends the session without recording it. Changes already made by an installer remain on disk. |

Finish or discard a session before switching games. Closing VIsta ends an unsaved session. A later rescan may recover evidence from a supported installer, but cannot recover the before snapshot.

**Frameworks → VISE** retains the explicit confirmation and bundle checks for its supported `Install-VISE.cmd`. When approved, VIsta takes a baseline, verifies the command again and waits for it to exit. Check both the exit status and the proposed file changes. An exit code by itself cannot confirm that installation succeeded.

## Keep older release files

In **Settings → Downloads and storage**, choose how many versions to retain per
project. The default is three. **Unlimited** keeps every version.

VIsta applies the setting to Downloads and Staging after you save a tracked
installation or update with a known release. A downloaded file and its staged
copy count together. VIsta also keeps releases in use and folders whose
contents it cannot verify, including stages with files you added or edited.
The count can exceed the limit when several releases contain the same installed
DLL or share an installed release tag. VIsta keeps those copies because it cannot
reliably identify which one is still in use.
Folders in previous storage locations require manual cleanup.

Review later, Discard, and edits to existing history leave package files in
place. After cleanup, the installation banner shows the recovered space and
any files VIsta could not safely remove.

## Read and correct history

In **Installations → Installation history**, expand a saved entry. VIsta shows the recorded time separately from installer time or tracking start and end times. It checks whether files still match. Use **Edit record** on a current installation to save a correction. The previous entry remains visible. Use **Edit project** in Installations to change a project URL.

![Sample per-game history with current, changed and superseded records](https://raw.githubusercontent.com/DeadshotOMEGA/GTA-VIsta/49d26447e87db59f2539a428a1202c423e60d4eb/docs/preview-16-history.png)

Mod Library compares the installed release with the latest release. A staged package alone does not establish an installed version. A missing or superseded installation stays in history. Frameworks shows relevant records for shared components. Mod Files shows the individual paths and which files are eligible to load.

## Scope and limits

- During a tracked session, VIsta compares before and after snapshots of the configured mod folder, runner `plugins` and `scripts`, known runner loader files and, for matching Americas Launcher games, the documented `pack/wardrobeNNN` folders. The snapshots include recognized nested ScriptHookVI plugins and non-overlapping loader search paths. Recognized installer manifests can also list supported companion files.
- Windows notifications may miss changes. The final scan includes new folders. VIsta uses content hashes to identify additions, modifications, removals and unambiguous moves. It cannot attribute a write to a particular process. An unchanged reinstall or a temporary file created and removed between snapshots can leave no lasting change.
- The tracker skips links, temporary files, logs and backups. Each snapshot is limited to 50,000 entries, depth 24, 1 GiB per file and 8 GiB total. Check any warnings about unreadable or omitted areas. Close programs using locked files and rescan.
- The default history location is `%LOCALAPPDATA%\GTAVista\installation-history\<game-id>.json`. A custom `GTAVISTA_HOME` changes the base folder. History stores approved paths relative to the selected roots, hashes, changes and metadata locally. It contains no copies of game files. Corrupt history is preserved for recovery.
