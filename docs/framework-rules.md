# Maintaining Frameworks & Dependencies

The official registry's `builds.json` carries an optional `framework_rules` section. The existing schema-1 index signs it together with the builds and listings. An older index can omit the section. A compatibility rule adds no mod listing, subscription, download or installation permission.

## How the app chooses rules

The preview ships a signed index in `crates/core/data/frameworks/`. Its seven build definitions and empty mod list do not replace the player's catalog. The scanner reads only its reviewed rules. It also verifies the official cached index again with the app's official Ed25519 public key. A valid, higher `revision` replaces the complete bundled set. An equal or lower revision, a missing section, or an unreadable or untrusted cache leaves the bundled set in use. Other catalogs, repositories and README text cannot override the rules.

## Reviewing a change

1. Edit the sibling registry's `builds.json` and increment the positive integer `framework_rules.revision`. Keep component IDs stable. A framework can have one `parent`, such as VISE for its own compatibility bridge. Keep the graph acyclic.
2. Cite the author's requirements or release notes in `sources`. Use HTTPS GitHub or GTA Hub URLs. Set `project` only for a confirmed repository root. Leave it out for bundled helpers or when the author has withdrawn the project. A source citation alone is never a download source.
3. List exact DLL, ASI and Luau basenames in `files`. Avoid a shared name such as `Achievements.dll` where multiple unrelated projects distribute it. Use an empty file list with a confirmed project for such rules. A filename is a clue and does not authenticate a file.
4. Each group in `requires` needs one provider from `any_of`. A `min` uses semantic versioning such as `0.7.1`. Set `optional` for an enhancement like PandaMart's extra VISE phone icon. Specify a four-part game version in `builds` only when supported by evidence. A game's build and a runner's version are separate.
5. A `conflicts` entry names a framework ID, an optional exact version and a diagnostic `code`. Add corresponding English and Dutch messages and a scenario test when adding a new diagnostic. Wardrobe Studio's [version-specific pause-menu warning](https://github.com/SirReborn/wardrobe-studio/releases/tag/v1.0.8) is one example.

Some files only establish their scripting runtime. Auto Tracker, Realistic Diving and Xbox Fight Guide use VISE Luau calls. Their rules cite the [runtime](https://github.com/letilav0/VISE) and leave the project unset. The [Fishing Reimagined source review](https://github.com/Likesmod/Fishing-Reimagined#release-status) describes the v1.0.0 scripts and helper plugins. It reports unresolved installer detections, so these entries also omit a download project. A dependency match never certifies that an executable is safe.

## Loader paths and duplicate review in Preview 21

A single game scan supplies Frameworks, Mod Library, Installations and Mod Files with paths, loader eligibility, hashes, linked projects and installation evidence. An active path shows where a plugin could run. Only recognized log evidence can establish what a loader reported. A scan does not run plugin code. Unknowns, inaccessible folders and ambiguous matches stay visible.

- On VODKA, check the configured native folder and declared search paths, VISE plugin and Luau directories, and `shvi/plugins` beside a ScriptHookVI runtime. The guide uses the selected runner, folder layout, inspected interfaces and reviewed rules. Keep the author's supporting files in their original layout. A README excerpt is guidance for the player.
- A matching name and SHA-256 at two eligible paths identifies a duplicate. Different names with matching hashes or matching names with different hashes require review. An ASI and its Luau companion have separate roles. Backups, disabled files, staging and helper libraries do not count as active copies.
- [Review conflict](https://github.com/DeadshotOMEGA/GTA-VIsta/blob/49d26447e87db59f2539a428a1202c423e60d4eb/docs/preview-21-compare.png) shows both files. **Keep both** stores a per-game decision under `reviewed-conflicts/<game-id>.json`. A new fingerprint of either file, path or loader setup prompts review again. **Show warning again** reopens a saved decision.
- **Disable duplicate** is limited to a pair with matching bytes and a supported destination. For LootGoblin on VODKA, keep the nested ScriptHookVI plugin and disable the extra top-level VISE ASI. For Gloves or StashBag, keeping the VISE copy requires a reviewed ViceHook rule, compatible build, verified bridge and matching VISE installer evidence. Leave UI assets intact. A third copy, missing evidence or incomplete check prevents a recommendation.
- With the game closed, VIsta rechecks the pair and renames only the confirmed extra ASI with an `.off` suffix. Restore it in [Mod Files](https://github.com/DeadshotOMEGA/GTA-VIsta/blob/49d26447e87db59f2539a428a1202c423e60d4eb/docs/preview-21-files.png). The additional read-only scan locations confer no new bulk, uninstall or safe-mode permissions.

## Building a local preview

Run these commands from the app checkout in PowerShell after reviewing the registry diff. Use this checkout's validator. Older versions of the tool omit the new field.

```powershell
$registry = (Resolve-Path '..\GTA-VIsta-registry').Path
$out = 'crates\core\data\frameworks'
$index = Join-Path $out 'index.json'
cargo build --locked -p registry-tools
if ($LASTEXITCODE) { throw 'Tool build failed' }
$tool = (Resolve-Path 'target\debug\registry-tools.exe').Path
& $tool validate $registry
if ($LASTEXITCODE) { throw 'Check the registry errors' }
& $tool build-index $registry --out $out
if ($LASTEXITCODE) { throw 'Index build failed' }
$rules = (Get-Content -Raw -Encoding UTF8 -LiteralPath $index | ConvertFrom-Json).framework_rules
if (!$rules.revision) { throw 'Missing reviewed framework rules' }
& $tool sign $index --key-file (Join-Path $HOME '.gtavista-keys\registry.key')
if ($LASTEXITCODE) { throw 'Signing failed' }
& $tool verify $index --public-key ((Get-Content -LiteralPath (Join-Path $registry 'registry.pub') -Raw).Trim())
if ($LASTEXITCODE) { throw 'Signature check failed' }
cargo test --locked -p aviary-core --lib framework_rules
if ($LASTEXITCODE) { throw 'Rule tests failed' }
cargo test --locked -p registry-tools
```

Keep the private key outside both checkouts. Keep the exact generated bytes of the index and its signature together. Rebuild the app after changing either file. These commands leave the public catalog untouched. Before a future publication, update the registry validation workflow's pinned tools revision to one that supports the field and check that the generated index contains the intended rules.
