# GTA VIsta Preview 28 · Key Bindings

**Windows x64 · 0.1.0-preview.28**
Open **Key Bindings** below **Mod Files**. Choose **Add Game** if you have no active game. The page shows function keys for one game at a time. You can browse the Mod Library without selecting a game.

![Function keys and assignments in a synthetic game](preview-28-keys-overview.png)

## Check a key

1. Select a key on the on-screen keyboard to filter the list. Select it again to remove that filter. The number on a key counts actions. The sidebar badge counts distinct keys that need review.
2. Search by key, project name, action or file in the title bar. For example, searching for **F1** excludes **F10**. **Clear filters** resets the search, key and filters.
3. Open a row to see the project, loader, action, context, evidence and other claimants. Select another claimant to compare its evidence. A loose file can appear as **Unlinked**. VIsta leaves project links unchanged.
4. Press **Escape** or use the close button to return to your list. You can use **Tab**, **Enter** and **Space** throughout the page. **Ctrl+K** focuses search. The physical function keys retain their normal behavior.

The screenshots use invented test data. Your actions and file paths depend on the game and the versions you have installed.

## Example · F10

In the example, VODKA documents a settings shortcut, VISE documents its Shared Mods Hub, and a LootGoblin script checks F10 for a snapshot. The script also checks whether tracking is enabled. A comment or log message mentioning F10 adds no extra action. All three together cause **one** possible conflict. Only a running game could show which actions actually fired.

![F10 evidence with three possible claimants](preview-28-keys-drawer.png)

If you want to keep these shortcuts, choose **Keep all**. For a pair, choose **Keep both**. This acknowledges that group for this game without changing any keys or disabling mods. Another unresolved group can keep the same key on the badge.

Choose **Reviewed**, open one of the actions and choose **Reopen** to restore the warning. A project display-name change preserves your decision. A changed file, path, provider, loader or new claimant can bring a warning back. VIsta stores decisions separately from duplicate plugin reviews in `reviewed-key-bindings/<install-id>.json` in its profile.

![Reviewed F10 with the option to reopen](preview-28-keys-reviewed.png)

## Read the evidence

| Label | What VIsta found |
| --- | --- |
| **Configured** | A recognized local setting. For example, 115 in VISE Menu’s `ui.toggle_vk` field means F4. A recognized saved choice can override a default. |
| **Declared** | A script checks a literal key or a simple constant. The script may also have an activation condition. |
| **Default · may differ** | A local guide, a script fallback or documentation for a recognized version. A saved preference could override it. |
| **Needs verification** | VIsta cannot confirm the owner or resolve a dynamic check. Open **Scan details** to see unresolved files. |

A coral **Conflict** indicates overlapping assignments with strong evidence. Amber **Possible conflict** indicates uncertainty, including whether a plain key handler reacts when a modifier is held. **Contextual overlap** means explicit modes or modifiers keep assignments apart. Lavender marks **Reviewed**. Blue marks a runner or framework and green marks a mod. **Include inactive** reveals disabled entries, which do not generate warnings.

**Configurable** shows controls with a known setting. Change the key in the provider’s own settings, then choose **Rescan**. **Read-only** covers controls without a known setting. This preview offers guidance only. It cannot capture, remap or write keys.

## When a shortcut is missing

Use **Rescan** after changing a mod, loader or configuration outside VIsta. Expand **Scan details** for the time, number of checked files, skipped items and providers with unknown bindings. The scan covers the runner, selected mod directories and recognized loader paths, including nested ScriptHook VI plugins. It checks supported INI, CFG, JSON, TOML, XML, Lua, Luau and local control tables. It also has limited defaults for VODKA 0.8.1 and VISE 0.9.7.

**Available** means no active assignment was found in that scope. Compiled-only controls, dynamic scripts, external companion applications, other software and undocumented settings can still use the key. VIsta skips caches, assets, backups, examples, linked applications and save data. It does not run scripts or fetch repository pages for this check.

A **Partial scan** pauses availability suggestions and new reviews. Check the listed reasons, finish any active installation, close tools locking the files, and choose **Retry**. A scan stops at 24 directory levels, 50,000 entries, 2 MiB per text file, 32 MiB total or 4,096 actions. VIsta keeps existing reviews during incomplete scans. If review storage is unreadable, preserve the file and check the folder permissions before retrying.

![Partial scan with the affected coverage shown](preview-28-keys-partial.png)

[View the narrow light theme in Dutch](preview-28-keys-narrow-nl.png) · [Return to the README](../README.md)
