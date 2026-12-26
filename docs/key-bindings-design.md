# Key Bindings · Preview 30

**Approved design · 38 decisions across five rounds** · [Issue #2](https://github.com/DeadshotOMEGA/GTA-VIsta/issues/2) · [Preview 30 guide](https://github.com/DeadshotOMEGA/GTA-VIsta/blob/49d26447e87db59f2539a428a1202c423e60d4eb/docs/preview-30.md) · [Preview 28 guide](https://github.com/DeadshotOMEGA/GTA-VIsta/blob/49d26447e87db59f2539a428a1202c423e60d4eb/docs/preview-28.md) · [Glossary](../GLOSSARY.md)

Preview 28 introduced local discovery and per-game conflict reviews. Preview 30 added safe rebinding, a way to record shortcuts discovered while playing and an on-demand README search for one project. [Preview 31](project-review-design.md) focuses on project review. Wider keyboard support, broader repository discovery, linked application settings and staging warnings are planned for Preview 32.

## What the player can do

| Player goal | Where to start | Effect |
| --- | --- | --- |
| Record what happened when pressing a key | **Add Binding** (9–14, 18) | Save an observation for one game, even when the scanner found no shortcut or the player is unsure which mod responded. |
| Find out what a mod's author says | **Search README** (33–38) | Review the author's instructions and choose which documented bindings to keep. |
| Change the key a mod uses | **Edit in VIsta** (1–8, 15–17, 19–20) | Preview a supported setting change, check conflicts and back up the file before writing. |
| Investigate a mismatch or recover a setting | **Needs review** or **Change History** (21–27, 29–31) | Compare evidence, verify observations or restore a previous choice. |
| Print or back up bindings | **Export bindings** (28, 32) | Save a printable reference, spreadsheet or backup for the selected game. |

Recording an observation, confirming what happened in game or accepting an author's documented binding leaves the mod's settings unchanged.

## Approved editing decisions · Round 1

### 1. Distinguish three ways to handle a binding

| Label | Meaning |
| --- | --- |
| Edit in VIsta | VIsta can identify exactly one existing, supported setting and change it safely. |
| Configure in mod | Show the player how to change the key using the mod's own controls. |
| Read-only | Show the evidence and explain the limitation when there is no supported way to change the binding. |

An existing VISE Menu setting can qualify for direct editing. Status HUD requires a recognized saved preference. Its F12 script default alone cannot establish the player's current key.

### 2. Keep scripts read-only

Continue to show script evidence, including LootGoblin's F10 snapshot action. Changing a script can affect how VIsta recognizes the action, verifies installed files and matches them to a project. Defer script editing until those relationships can be preserved.

### 3. Capture supported keys

Offer F1–F12 on the visual keyboard and through an explicit **Press a key** control. Accept Ctrl, Shift and Alt combinations only when the target setting supports them. Escape cancels capture. Reject unsupported combinations without dropping modifiers.

### 4. Change one binding at a time

Preview the project, action, exact setting, previous and proposed keys, stored values and conflicts before saving. Preserve formatting, comments and unrelated settings. Leave swaps and bulk changes for later.

### 5. Keep conflict review separate from saving

| Proposed key | Behaviour |
| --- | --- |
| Available | Allow saving. |
| Contextual overlap | Explain the separate contexts. |
| Possible conflict | Ask for confirmation. |
| Conflict | Require explicit confirmation of the conflict. |
| Unsupported combination | Prevent saving. |

Confirming a change leaves the overlap open for review. **Keep both** and **Keep all** remain separate decisions for the selected game.

### 6. Protect live settings

Keep inspection available and explain how to resolve each block. Prevent configuration changes while the game or affected application is running, installation tracking is active or awaiting review, or the relevant scan is incomplete. Also block changes if the file has changed since opening the editor, the setting is ambiguous or VIsta cannot create a backup.

### 7. Preserve a recovery path

Create a configuration backup before writing. **Undo last change** returns to the previous binding. **Restore default** requires a verified original default. **Change history** lets the player review and restore an earlier binding. **Recover backup** offers recovery of an earlier configuration file after reviewing its contents. Keep unrelated changes intact when restoring individual bindings.

### 8. Detect overwritten customizations

Remember the player's choice. If a rescan finds a different setting after an update, show the action, previous choice and current key. Offer **Reapply**, **Keep current** or **Review**. Validate the new format and check conflicts again before reapplying. Never rewrite the setting automatically.

## Approved observations and editing experience · Round 2

### 9. Open one Add Binding drawer

- Place **+ Add Binding** beside **Rescan** in Key Bindings.
- When the player selects a function key on the visual keyboard, offer **Add Binding** with that key preselected.
- In Project Details, add a **Key Bindings** section with **+ Add Binding** for the current project.

### 10. Record what the player saw

Collect the project, function key, any Ctrl, Shift or Alt modifiers, action description, activation context and optional notes. Offer both a key selector and **Press a key**. The activation choices are **Always**, **During gameplay**, **While a menu is open**, **Under specific conditions** and **Unknown**. Record the selected game, date and installed version when known.

### 11. Allow incomplete identification

Make the project picker searchable. Include installed projects and frameworks, the active runner, linked portable applications and unlinked mod files, even when the scanner found no bindings. Exclude projects that are only downloaded or staged. **Unknown project** lets the player record a shortcut immediately and identify its owner later.

### 12. Include observations in conflict detection

Active observations occupy their keys on the visual keyboard and remove those keys from **Available**. Include them in conflict checks, **Keep both** and **Keep all**. Classify an overlap with uncertain activation conditions as a possible conflict. Add an **Observed** filter and show **Observed by you** as the source. An observation alone never grants permission to edit the underlying setting.

### 13. Reconcile observations with scan results

Keep the player's report as evidence, including when a scan later identifies the same action. Avoid counting an action twice.

| Evidence for an action | Result |
| --- | --- |
| Observed F3, default F12 | Show F3 as current and keep F12 as the default in Details. |
| Observed F3, detected F3 | Show one assignment with both sources. |
| Observed F3, configured F4 | Flag the disagreement for review. |
| Same project and key, different actions | Preserve both actions. |
| Similar names, uncertain match | Ask the player whether these represent the same action. |

### 14. Keep observations with their game

| Event | What happens to the observation |
| --- | --- |
| Project renamed, game restarted or rescanned | Preserve it. |
| Mod disabled | Mark it inactive and exclude it from conflicts. |
| Mod re-enabled | Reactivate it. |
| Mod updated | Retain it and check for matching settings before asking the player to verify it (decision 22). |
| Mod uninstalled | Archive it as inactive. |
| Mod reinstalled | Offer to restore and verify it. |
| Different game selected | Show that game's observations separately. |

Players can edit or delete their observations without changing any mod files.

### 15. Keep the action in view

Use the existing right-hand drawer. Show the project, action, current key, evidence and editing capability at the top. Follow with the key editor, available alternatives, conflicts, expandable **Source & Evidence** and **Change History**, then **Save Changes**. Show **Restore default** only for a verified default.

After a successful change from F4 to F3, keep the drawer open on the same action and follow it to F3. Offer **Edit observation** and **Delete observation** separately from changing a setting.

### 16. Retain backups and change history

Keep the original configuration plus the 20 most recent backups per file, separately for each game. Back up before every configuration change. Retain lightweight change history until the player clears it. Add backup management and **Open backup folder** to **Settings → Storage**. Preview differences before recovering an entire file. Preserve unrelated settings when restoring an individual binding.

### 17. Suggest replacement keys

After a complete scan, suggest fully unassigned function keys first, supported modifier combinations with no known conflicts second, and keys used only in separate contexts third. Explain contextual alternatives. Selecting a suggestion fills the editor and previews the change. Saving still requires an explicit action. Withhold suggestions during an incomplete scan.

### 18. Allow observations during play

Players can add, edit and delete observations while the game is running. The safeguards in decision 6 still apply to configuration changes. Listen for key capture only while VIsta has focus and the player has explicitly started capture.

## Approved editing limits, review and exports · Round 3

### 19. Support a defined set of configuration formats

| Format | Preview 30 behaviour |
| --- | --- |
| INI, CFG | Edit a recognized key setting when its owner and exact location are unambiguous. |
| JSON | Edit only supported project-specific settings. |
| TOML, XML | Detect bindings and show evidence only. |
| Lua, Luau | Detect bindings and show evidence only. |
| DLL, ASI | Offer configuration guidance where available and let players record observations. Leave binaries untouched. |

Give VISE Menu and Status HUD dedicated support for recognized saved settings. Preserve comments, formatting, capitalization, encoding and unrelated values. For example, a recognized VISE Menu setting stores F4 as the number 115. Keep the numeric representation when changing the key.

### 20. Prepare a disabled mod

Allow edits to supported settings for disabled mods under the same safeguards as active mods. Show **Mod disabled** and preview the conflicts that enabling it would create. Saving leaves the mod disabled. Inactive assignments stay out of active conflicts.

### 21. Resolve a binding discrepancy

If one action has competing current keys, show **Binding discrepancy** in its drawer. For example, Status HUD may have a configured F4, an observed F3 and an original default of F12. Offer **Confirm F4**, **Confirm F3** and **Investigate later**. Confirming the observation records what the player verified and leaves the configuration unchanged.

While unresolved, treat F3 and F4 as potentially occupied and exclude them from suggestions. Keep F12 visible as the default. Count the action once. A mismatch between an observation and a fallback default alone follows decision 13.

### 22. Recheck observations after updates

After a confirmed update, automatically reconfirm an observation when the same action has a matching saved setting. Mark other unverified observations **Needs verification** and offer **Still correct**. Keep those observations in possible conflict detection. A restart or ordinary rescan alone never requires reconfirmation.

### 23. Explain changes to saved preferences

| Evidence | Notification |
| --- | --- |
| A different key and a confirmed newer installed version | Binding changed after update |
| A setting changed outside VIsta without a confirmed update | Binding changed outside VIsta |
| A previously recognized setting disappeared | Binding could no longer be located |

Preserve the previous choice in all three cases. Offer recovery only where applicable, following decisions 6–8. Never recreate a missing setting automatically.

### 24. Identify shared configuration

When VIsta can establish that projects or games share a configuration, display **Shared configuration** and list the affected projects or games. Allow an edit only when the setting and its effects are understood. Otherwise disable direct editing and provide guidance.

### 25. Preserve later changes during recovery

If the player changes a graphical setting after rebinding F4 to F3, **Undo last change** restores F4 and preserves the graphical setting. If another change also affected the key, show a fresh comparison before restoration. Recovering a whole configuration file requires a separate preview and explicit confirmation.

### 26. Filter by capability, evidence and review status

| Filter | What the player sees |
| --- | --- |
| All | Active assignments |
| Conflicts | Unresolved conflicts and possible conflicts |
| Available | Unassigned function keys after a complete scan |
| Editable | Bindings VIsta can change directly |
| Configure in mod | Bindings the player can change through the mod |
| Read-only | Bindings with no supported editing method |
| Observed | Assignments the player recorded, including those with matching scan evidence |
| Needs review | Discrepancies, changed or missing customizations and observations awaiting verification |
| Reviewed | Previously accepted overlaps |

Keep **Include inactive** as a separate checkbox. Replace the earlier **Configurable** filter with the distinct editing capabilities.

### 27. Separate conflicts from other review work

Keep the sidebar badge limited to distinct function keys with unresolved conflicts or possible conflicts. Show other items needing attention in an amber notice on the Key Bindings page, with a count and a **Review** shortcut to **Needs review**. A verification request alone leaves the conflict count unchanged.

### 28. Export bindings

Provide **Export bindings** with three local formats. Include project names, keys, actions, activation contexts and conflict status. Exclude personal filesystem paths by default.

| Format | Purpose |
| --- | --- |
| HTML | Printable keyboard reference |
| CSV | Spreadsheet analysis |
| JSON | Backup of observations and customization preferences |

Leave importing and applying exported changes for a later preview.

## Approved review, recovery and export rules · Round 4

### 29. Remember a resolved discrepancy

Keep the player's confirmation for that game and action across restarts and rescans. Reopen the discrepancy when the relevant configuration, installed version or observation changes. Confirming F3 while the file says F4 records the player's finding without changing the file.

### 30. Distinguish an incomplete scan from removal

Preserve all observations when a scan is incomplete. An unavailable folder or a missing scan result alone cannot establish removal. Archive an observation only when reliable evidence shows that its project was uninstalled.

### 31. Check compatibility before recovering a file

Prefer restoring one binding. Before a whole-file recovery, compare versions, warn of compatibility risks, preview the differences and require explicit confirmation. Block whole-file recovery when the configuration format is known to be incompatible.

### 32. Choose the scope of an export

| Format | Default scope | Other option |
| --- | --- | --- |
| HTML | All active bindings in the selected game | Current view |
| CSV | Current filtered view | All active bindings in the selected game |
| JSON | Complete observations and customization preferences for the selected game, including inactive and archived observations | Always independent of view filters |

## Approved repository hotkey discovery · Round 5

### 33. Search one project on demand

Place an optional text box beside **Search README** in both Project Details and the Key Bindings drawer. Make the search available for a project with a linked repository even when the scanner has found no shortcuts. Show the selected project, repository host, documentation version or branch and last checked time. Leave ordinary local rescans independent of repository searches.

### 34. Accept a link, heading or text clue

| Search input | Starting point |
| --- | --- |
| Empty field or the project's repository URL | Search the entire README. |
| Link to a README section | Resolve the anchor and prioritize that section. |
| Copied heading | Find the heading and examine its contents. |
| Sentence or short passage | Find the passage and examine the surrounding paragraphs. |
| Configuration filename, such as `GTA6SaveManager.ini` | Find the relevant instructions and nearby settings examples. |
| Key, such as `F8` | Find references to that key and show their context. |

Use the selected project's repository. A pasted link supplies a location within that source and leaves project links unchanged. Match copied text despite differences in capitalization, spacing, punctuation and Markdown formatting. If several sections match, show their headings and let the player choose which to inspect.

### 35. Find instructions across related sections

Show the player's requested location first. Also look for related information under controls, hotkeys, keybinds, keyboard shortcuts, configuration, settings, usage, commands, installation, troubleshooting, compatibility and known issues. Recognize combined headings such as **Controls & Hotkeys**. Read tables, lists, prose, expandable sections and relevant configuration examples, including fenced INI blocks.

Connect repeated references to one action. A controls table can explain what a shortcut does while a configuration example explains how to change it. Keep alternatives and references to another mod or runner separate from this project's assignments.

### 36. Preview findings with their sources

Group results into **Documented bindings**, **Configuration**, **Potential conflicts** and **Alternative keys**. For each finding, show the source heading, version or branch and a link to the original instructions. Include **View README** and **Add selected bindings**. Show other keyboard keys and controller combinations as reference material while Preview 30 focuses on F1–F12 and supported modifiers.

### 37. Ask before adding documented bindings

Searching alone leaves the keyboard, availability suggestions and conflict counts unchanged. Only the findings the player selects and confirms become **Documented** bindings. Preserve their source when combining them with existing evidence for the same action.

| Evidence | What it establishes |
| --- | --- |
| Configured | A recognized setting on this installation specifies the key. |
| Declared | The installed script checks the key. |
| Observed | The player reports seeing the action in this game. |
| Documented | The author describes the shortcut for the project. |

An accepted documented assignment can raise a **Possible conflict** when there is no stronger evidence for the current key. If a verified local setting specifies a different key, use that setting and retain the documented value as reference. Apply decisions 13, 21 and 29 to observations and discrepancies. Never count one action twice or treat README instructions as authority to edit a file.

### 38. Remember useful locations and respect the installed version

Prefer the README for the **Installed version** when a matching release is available. Clearly label a fallback to the default branch. Search cached content locally when possible to reduce GitHub and GTA Hub requests. Show when the document was last checked.

Remember successful section headings and anchors, accepted bindings, configuration filenames and instructions, the repository version and the last check per project. Keep arbitrary pasted text temporary. After an update, offer **Check README again** using the saved locations. Keep a project's documentation separate from each game's local settings and observations.

## Worked example · GTA 6 Enhanced Save Manager

For [GTA 6 Enhanced Save Manager](https://github.com/Observe-1/gta6-auto-n-save-manager), both inputs below should lead to the same two documented function keys, with the requested section first.

| Input | Relevant content |
| --- | --- |
| [Link ending in `#controls--hotkeys`](https://github.com/Observe-1/gta6-auto-n-save-manager#controls--hotkeys) | A table describing what F2 and F8 do. |
| Configuration (\`Settings\` Tab & \`GTA6SaveManager.ini\`) | The in-game settings instructions and the nearby INI example containing the hotkey settings. |

| Finding | Expected preview |
| --- | --- |
| F2 and F8 in the [v4.1.1 controls table](https://github.com/Observe-1/gta6-auto-n-save-manager/blob/v4.1.1/README.md#controls--hotkeys) | Two selectable actions. F2 toggles the menu and F8 toggles timed autosave. Repetitions in the installation steps or INI example add evidence to those actions. |
| `[hotkeys]` in the [configuration example](https://github.com/Observe-1/gta6-auto-n-save-manager/blob/v4.1.1/README.md#L116-L137) | Show the in-game Settings option, the filename and the `toggle` and `autosave` entries as guidance. |
| F4, F6 and Insert in an [installation tip](https://github.com/Observe-1/gta6-auto-n-save-manager/blob/v4.1.1/README.md#L104) | Display as alternatives. Suggestions alone never reserve a key. |
| LarpMoreBetter also uses F2 | Show a compatibility note. This does not establish that the player runs LarpMoreBetter. |
| The [main branch guide](https://github.com/Observe-1/gta6-auto-n-save-manager/blob/main/README.md#controls--hotkeys) mentions `Unbound` | Label the source. The v4.1.1 guide omits this option, so avoid presenting it as a verified feature for that release. |

If the player accepts F2 and F8 but a recognized local setting assigns the menu to F3, show F3 as the current menu key. Keep F2 in the source details and check F8 for possible overlaps. The search and acceptance steps never rewrite the INI file.
