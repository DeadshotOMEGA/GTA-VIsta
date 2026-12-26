# GTA VIsta 0.1.0-preview.22

Windows x64 · Local preview · [Roadmap](previews-21-23-plan.md#check-22) · [Previous preview](preview-21.md)

## If Americas Launcher moved VODKA

**Keep the old runner registered.** Its links, versions, files and installation history help identify what you still need. A second `vodka.exe` at another path gets its own profile. Switching profiles leaves both installations in place.

1. Open **Settings**. If VIsta offers **Use this runner**, check the executable and version first. If the runner is already listed, select it. Otherwise choose **Add Game** and import from Americas Launcher or browse for the new runner.
2. Check the active path. A common new location is `%LOCALAPPDATA%\vodka\vodka.exe`. The older one is `%LOCALAPPDATA%\AmericasLauncher\sources\vodka\target\release\vodka.exe`. A launcher data folder alone cannot identify a runner.
3. In **Compare installations**, choose the **previous** executable and click **Compare**. The arrow points to the active target. Expand a project to see paths, versions and reusable downloads. The Wardrobe pack check refers to the game folder. Two runners can share that folder.
4. Set up missing loaders and frameworks first. Open the installation guide for each missing mod. Check Staging and Downloads before downloading another copy. Use **Track installation** before running a third-party installer or copying files yourself.
5. Click **Rescan**. If matching files are present, use **Review links**, check the paths and click **Restore links**. This adds selected associations to the active profile. It leaves file ownership, installation history and the previous profile intact.

![Comparison grouped by loader, dependency and project](preview-22-compare.png)

| Comparison | Meaning |
| --- | --- |
| Present | An eligible file has matching bytes. |
| Different file | The same path contains different bytes. |
| Inactive | The file is disabled or its loader is inactive. |
| Partial | The project's files have mixed results. |
| Link available | VIsta found an unclaimed, eligible match for a saved association. |
| Check manually | The evidence may be historical, incomplete or inactive. |

If the previous executable has disappeared, saved links and installation records can still help with a manual checklist. An incomplete scan disables link restoration. Recheck ambiguous matches and shared runtimes manually.

## Paths, launching and storage

In **Settings → Game locations**, use **Browse** to override a detected location. The copy icon puts the path on the clipboard for an installer. The folder icon opens the location or the application's parent. Reset restores detection for the field. Browse for another runner through the game picker to keep profiles separate.

![Game locations and launcher controls](preview-22-locations.png)

- **Launcher application** is the executable to open. Confirm the suggestion or select your own. **Launcher folder** sets its working directory. **Open Launcher** appears on the sidebar and in the collapsed game menu. It rechecks the paths and leaves mod state alone. **Play** and **Play without mods** keep their runner-specific behavior.
- **Game folder** contains `game_scarlett_master.exe`. **Saves folder** is a setup reference. Choose the correct profile when multiple folders appear. VIsta neither changes saves nor passes them to installers.
- **Mods**, **Plugins** and **Scripts** describe the selected runner's loader paths. The inventory also checks additional native search locations from a matching VODKA launcher configuration. External files may be visible without supporting toggles or automatic linking. Updating VIsta's paths does not reconfigure the loader.
- **VIsta storage** is shared across runners. Downloads holds originals and Staging holds extracted packages. Applications reserves a directory for portable apps. Changing a location leaves existing files in place.

## Optional PortWatch information

Paste the [ExtendedShops listing](https://portwatch-vi.xyz/mods/#extendedshops) into **Add Source** or a project's PortWatch field. Click **Preview PortWatch** and check for `iMex6K/ExtendedShops`. Use **Link PortWatch** for an existing source or **Add source and link** for a new one. VIsta checks exact repositories and approved aliases. Review any unsupported or ambiguous match manually.

![Linked project drawer with example community reports](preview-22-portwatch.png)

Local names and pasted covers take precedence. Resetting an override reveals linked information or the repository fallback. **Unlink** removes the association and preserves the source, local appearance and installed files. Votes and author verification are PortWatch observations. Repository releases and assets remain authoritative for downloads.

VIsta resolves the fragment locally against shared [snapshot](https://portwatch-vi.xyz/data/mods.json) and [Lab](https://portwatch-vi.xyz/api/lab/mods) feeds. Only an explicit preview or linked projects require those feeds. VIsta reuses cached responses, honors retry delays and can show previously cached data offline. Remote text is displayed as text. Linked artwork uses restricted HTTPS hosts, bounded PNG or JPEG data and a local cache. Unsupported images fall back to existing art. Review reuse terms before public distribution.

## Frameworks and installation review

- **Frameworks → Show details** compares component names and hashes with saved package entries. **Matches bundled runtime** lists possible suppliers and releases separately from component version, interface level and dependent mods. Check the supplier before replacing a shared runtime. Several LootGoblin releases can include the same ScriptHookVI DLL. The package release cannot establish the DLL version. This distinction also applies to Wardrobe Studio and UiKit.
- **Run Install-VISE.cmd** requires a matching pinned Windows bundle. This preview adds [VISE 0.9.5](https://github.com/letilav0/VISE/releases/tag/v0.9.5). Copy the runner folder, close the game, confirm the path and review the installer's questions. VISE may move files and offer optional components. Modified and unsupported bundles retain manual folder access. Diagnostic tool version support remains unchanged.
- **Finish and review** compares both complete loader inventories. It can identify an unchanged original alongside an added, overwritten or re-enabled plugin. Existing duplicates are labeled separately. A unique move records both paths. Newly introduced copies start unselected and cannot be linked by that review. Acknowledge the warning before either save action. **Keep both** and any file action remain separate decisions. Discarding a review cannot undo another installer's changes.

![A newly introduced plugin copy requires review before saving](preview-22-review.png)

If a linked plugin disappears, check **Frameworks**, **Installations** or the project drawer for **Repair project link**. The remaining `{mods}/shvi/plugins/auto_tracker.asi` may match a missing `{exe}/plugins/auto_tracker.asi`. VIsta rechecks bytes, loader, project evidence and competing claims when you confirm. It preserves the Luau association, version annotations and original history. Choose **Leave unchanged** to dismiss a suggestion for this scan. Rescan to reconsider.

![Framework details showing three matching LootGoblin package entries and the dependent plugin](preview-22-bundles.png)

## Local testing

The screenshots use simulated projects in offline Edge. Automated checks use isolated files and profiles. The Windows binaries are unsigned. Extract the entire portable folder before testing. The portable and installed builds normally share the current user's VIsta profile.

The Windows verification run covered 322 Rust tests, 106 frontend tests and 101 offline Edge scenarios, including 11 recovery and metadata cases. Two additional opt-in checks verified the official VISE 0.9.5 tree and prepared the fixed installer command against an isolated profile without running it. Use `node scripts/test-preview-network.mjs --recovery --screenshots` after building the user interface to reproduce the illustrated scenarios.

See `target/preview-22/verification.md` and `target/preview-22/SHA256SUMS.txt` in the local workspace for package checks and test results. Preview 23 remains separate.
