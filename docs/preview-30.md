# GTA VIsta Preview 30 · Key Bindings

Windows x64 · `0.1.0-preview.30` · [Approved design](key-bindings-design.md) · [Implementation plan](preview-30-plan.md) · [Project Details](preview-29.md)

**Add Binding** records what happened in your game. **Search README** finds shortcuts the author describes. **Edit in VIsta** changes a supported setting after you review it and choose **Save changes**.

![Function keys, filters and active assignments in a synthetic game](preview-30-overview.png)

## Record a shortcut while playing

1. Select the game in VIsta. Open **Key Bindings**, choose the function key you pressed and click **Add Binding**. You can also start with the button beside **Rescan** or with **Project Details → Current Installation → Key Bindings**.
2. Choose the installed project, framework, runner, linked application or loose file. If you're unsure, use **Unknown project** and identify it later with **Edit observation**. Projects with no detected shortcuts can still be selected.
3. Pick **F1–F12** and any Ctrl, Shift or Alt modifiers. **Press a key** listens only during capture. Escape or leaving the control cancels it.
4. Pick an existing action if this is another source for the same shortcut. Otherwise enter a description, when the shortcut works and any notes. Choose **Save binding**.

![Recording an observed F8 shortcut](preview-30-observe.png)

Observations belong to one game. You can correct or delete them without changing a mod. Disabled owners drop out of active overlaps. Use **Include inactive** to see them. If VIsta can verify removal it archives the observation. When the mod returns, choose **Restore and verify**. After an update, confirm **Still correct** only if the shortcut still works.

## Understand a conflict

**Available** means VIsta knows of no active assignment. Compiled code, dynamic shortcuts and external application settings can be invisible. An incomplete scan suspends availability, suggestions, edits and new overlap reviews. Check **Scan details** and retry after resolving access or missing folder problems.

- **Conflict** means two independent actions can respond together. **Possible conflict** includes uncertain evidence, such as a bare key that could also react when a modifier is held. Separate contexts can create a **Contextual overlap**.
- **Keep both** or **Keep all** records your decision for this game. Open **Reviewed** to reopen it. A changed participant or binding can also reopen a review. Saving a key leaves this decision to you.
- A **Binding discrepancy** concerns one action. For example, if you saw F3 and a saved setting says F4, both keys remain reserved. A fallback F12 remains visible as the default. Choose **Confirm F3**, **Confirm F4** or **Investigate later**. Confirming a key leaves the mod file alone.

The sidebar counts distinct keys with open conflicts. The separate **Needs review** notice also covers discrepancies, missing settings and verification requests.

![Choosing between an observed and a configured key](preview-30-discrepancy.png)

## Find shortcuts in a repository

In **Project Details → Current Installation** or an action drawer, choose **Search README**. For a project without any known shortcuts, use **Key Bindings → Find shortcuts** and select its repository. Leave the clue blank to search the whole README, or enter a heading, passage, filename, key or same-project link.

For [GTA 6 Enhanced Save Manager](https://github.com/Observe-1/gta6-auto-n-save-manager), try either of these clues.

- [Controls & Hotkeys](https://github.com/Observe-1/gta6-auto-n-save-manager#controls--hotkeys)
- `Configuration (Settings Tab & GTA6SaveManager.ini)`

Look for **F2** for the menu and **F8** for timed autosave. The settings example explains where to edit the keys. F4, F6 and Insert in a tip are alternatives. A warning about another mod using F2 does not establish that it's installed. Check the source and version, tick only relevant findings and choose **Add selected bindings**. Link a finding to the correct local action when prompted. If the saved menu key is F3, VIsta keeps F3 current and shows F2 as documentation.

![Reviewing example shortcuts, instructions, alternatives and warnings](preview-30-readme.png)

Local scans work offline. Searching requests one selected GitHub or GTA Hub README. VIsta tries a matching installed version with and without a leading v. The release selected for download in Project Details does not control this lookup. A default branch can differ from your installation. Only bounded UTF-8 documents up to 512 KiB are supported. Unusual formatting may require manual verification.

Search clues stay local. VIsta reuses recent copies for 24 hours and remembers matching headings. **Check README again** requests a refresh. When a refresh fails, check the date of the cached copy. If there is no usable copy, try later or record an observation. Searching or closing the preview adds no assignments.

## Change one setting

| Filter | What to do |
| --- | --- |
| Editable | Choose a key, inspect the suggested alternatives and use **Preview change**. |
| Configure in mod | Follow the provider's controls or instructions, then rescan. |
| Read-only | Inspect the evidence or record an observation. VIsta leaves scripts and binaries untouched. |

VIsta can change unambiguous supported INI and CFG values, numeric VISE Menu `ui.toggle_vk` and a single recognized Status HUD `menu_key` override. For example, F4 → F3 in VISE changes 115 → 114. Only supported inline modifier formats offer modifier editing. Missing settings, ambiguous owners, duplicate fields, unsupported schemas, Insert and script defaults alone cannot authorize a write.

Close the game, its launcher and any affected companion app. Finish tracking and review, leave Safe Mode and run a complete rescan. Check the project, file, current key, stored value, proposed replacement and affected actions. Explicitly acknowledge a conflict or shared effect before saving. A preview expires after five minutes. If the file or report changes, rescan and preview again. Editing a disabled mod shows its potential conflicts and leaves it disabled.

![Reviewing a single setting change before saving](preview-30-edit.png)

## After an update or a mistake

**Reapply** previews your remembered key. **Keep current** accepts the current setting. VIsta distinguishes a confirmed update from a change made outside the app. If a setting disappears, check **Needs review**. VIsta does not recreate the missing field.

- **Undo last change** and **Change history** restore just the binding, preserving unrelated changes. **Restore default** appears only for a known applicable default.
- Under **Settings → Storage → Key binding backups**, open the backup folder or choose a copy and **Compare backup**. **Recover backup** replaces the entire file, including unrelated settings. Review the comparison and version warning first. A damaged or incompatible backup is blocked.
- VIsta keeps the original and 20 recent pre-change copies per configuration file. Clearing history leaves backups in place. If recovery detects a third version of a file, preserve both the current file and the backup for manual comparison.

![Comparing a whole-file backup before recovery](preview-30-backup.png)

## Export a reference

Choose **Export bindings**, check the selected game and scope, then **Save as…**. Pick a location outside the game and VIsta profile. The native dialog lets you cancel.

| Format | Initial scope |
| --- | --- |
| HTML | All active bindings in a self-contained printable table. You can choose the current view. |
| CSV | The current filtered view, including an Available list. You can choose all active bindings. |
| JSON | A versioned snapshot for this game, including inactive and archived observations and preferences. There is no import action. |

Review notes before sharing a JSON file. The export omits backup contents and filters personal paths. The screenshots in this guide use fictional test data.

![Export format and scope](preview-30-export.png)

[See the Dutch light theme in a narrow window](preview-30-edit-nl.png)

## Run the local build

Close any earlier instance of VIsta first. Run `target\preview-30\release\gtavista.exe` with its adjacent resources, or extract the entire portable ZIP and run the executable there. A normal launch uses your existing VIsta profile. The optional Windows installer is unsigned. Compare its SHA-256 with the supplied checksum before using it.
