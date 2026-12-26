# GTA VIsta Preview 28 implementation plan

**Target** `0.1.0-preview.28` · **Platform** Windows x64 · **Status** Implemented locally · [User guide](preview-28.md)

**Roadmap update** · [Preview 29](preview-29.md) covered Project Details and [Preview 30](preview-30.md) added key rebinding. [Preview 31](project-review-design.md) focuses on project review. Wider keyboard and external settings support are planned for Preview 32. The original Preview 28 goal below remains historical.

A player can open **Key Bindings**, select **F10**, see which runner, loaders and mods might respond, inspect the evidence for each action, and decide whether to keep the overlap. The page works offline. It never changes the keys the game receives.

## Step 0 — Set the Codex Goal

When the user requests implementation, read this plan and the local `target/preview-27/verification.md` first. Before changing code, check the current Goal with the Goals tool. Create the following Goal, or resume it if it is already active. Keep the planning pass separate from implementation.

> Deliver GTA VIsta Preview 28 locally for Windows x64. Implement Steps 1–6 of this plan so a player can inspect F1–F12 for the selected game, identify each binding's project, action, source and confidence, distinguish actionable overlaps from contextual or inactive entries, and keep or reopen reviewed conflicts per game. Preserve Preview 27 behavior and all existing game, mod and profile data. Keep runner and mod files read-only. Pass the Step 7 acceptance matrix and Step 8 release checks. Deliver the executable, unsigned installer, portable ZIP, checksums, screenshots, verification notes and user guide. Use isolated fixtures. Do not install, publish, launch the game, run third-party installers or implement Previews 29–30. Stop after Preview 28.

Track the numbered acceptance checks against this Goal. Record actual results, skipped checks and limitations in the handoff. Mark the Goal complete only when the required behavior and deliverables have been verified.

## Step 1 — Fix the scope and capture the baseline

| Preview | Player outcome |
| --- | --- |
| **28 · Key Bindings** | A dedicated page, local function-key discovery, visual keyboard, project attribution, evidence drawer, overlap detection and per-game review decisions. |
| **29 · Project Details** | A redesigned project drawer with an Install & Update Guide. |
| **30 · [Rebinding](key-bindings-design.md)** | Key capture, observed bindings, on-demand README search for one project, supported configuration edits, validation, change previews, backups, undo, restore, update protection and exports. |
| **31 · Wider discovery** | Broader GitHub and GTA Hub discovery, linked portable app settings, staging warnings, wider keyboard support and shortcuts from other pages. |

- Preserve [Mod Library filters](../README.md#library-filters), [manual ZIP import](preview-24.md), large-file approval, [portable applications](preview-23.md), [locations and recovery](preview-22.md), installation tracking, loader diagnostics, source refresh and project links. Keep Mod Lists hidden.
- The [existing hotkey check](../crates/core/src/engine.rs) compares declared catalog claims during installation planning. Leave it intact. Declarations alone cannot establish the current binding of a manually installed mod.
- Use synthetic fixtures for two installations, one with redirected loader folders. Simulate a Preview 27 profile, a pending install, an incomplete scan, and conflicting bindings. Record fixture hashes before testing. Use the observations below to build the fixtures without copying personal files.
- Only explicit review decisions may write new VIsta profile data in this feature. No runner edits, input hooks, global key capture, binary patching, script execution, background network requests or new permissions.

### Local examples to reproduce

These observations come from the earlier investigation of VODKA 0.8.1 and VISE 0.9.7. They guide test design. Resolve actual values and paths for every selected game. Do not ship a personal key map.

| Evidence | Expected interpretation |
| --- | --- |
| `plugins/vise-menu-settings.json` contains `ui.toggle_vk = 115` | VISE Menu is configured for **F4**. Decode [Windows virtual-key codes](https://learn.microsoft.com/en-us/windows/win32/inputdev/virtual-key-codes) only in recognized fields. Prefer that setting over the [VISE default](https://github.com/letilav0/VISE/blob/v0.9.7/README.md). |
| `scripts/auto_tracker.luau` checks `vise.input.just_pressed("F10")` | One LootGoblin force-snapshot action. Its comment, log text and button caption describe the same action. The script checks a separate enabled flag. File presence cannot prove execution. |
| The [VODKA guide](https://github.com/skuza-oss/vodka/blob/v0.8.1/README.md) documents F10 settings and the VISE guide describes an F10 Shared Mods Hub | Show a possible F10 overlap when supported by local evidence. Distinguish runner and framework defaults from confirmed settings. The repository links here are design references only. |
| `scripts/status-hud.luau` defines `CONFIG.menu_key = "F12"` and reads a saved preference | Show **F12** as a default. A valid saved choice can override it. A reference to the VISE F4 page does not create a second Status HUD shortcut. |
| `mods/VarIableWeather.ini` has `dev = 0` and a comment listing F1–F12 | The supported range creates no bindings. Developer-only controls remain inactive. A real assignment to Home or PageUp is outside the function-key view. |
| VODKA documents F7 and F8. The [LootGoblin guide](https://github.com/Matotoru/LootGoblinTracker/blob/v1.6.3/README.md) lists both for native map actions | Show runner evidence now. Do not infer the portable app's current keys from a plugin filename. Defer external settings and repository matching to Preview 32. |

## Step 2 — Connect a bounded scan to the selected game

1. Add a Rust `key_bindings` module under [aviary-core](../crates/core/src/lib.rs). Separate discovery, parsing, conflict grouping and review persistence. Register narrow Tauri commands in [the desktop bridge](../app/src-tauri/src/lib.rs) and matching types in [api.ts](../app/src/api.ts).
2. Reuse the annotated [framework report](../crates/core/src/frameworks.rs), [inventory](../crates/core/src/inventory.rs) and [location fingerprint](../crates/core/src/locations.rs). After a successful `framework_scan`, retain the minimal path, loader, project and enablement context in memory under an opaque scan revision. Return the revision with the report. Do not add text parsing to installation snapshots or block the first Mod Library render.
3. Run `scan_key_bindings(install_id, revision)` on a blocking worker. Resolve roots on the Rust side and recheck the active game, revision and folder fingerprint before publishing. Accept no webview-supplied paths, file contents or key definitions. Discard stale results after relocation, switching game, removal or a newer scan. Keep one in-flight scan per revision.
4. In [the shared query hooks](../app/src/hooks/data.ts), start one follow-up scan for the page and sidebar together. Key the query by installation and revision. Refresh on a new inventory, a completed install or a manual **Rescan**. Coalesce focus events and reuse unchanged parsed facts in memory. A forced rescan re-reads candidates. Clear old counts and close stale drawers when changing games.
5. Show a timestamp, scan coverage and readable reasons for missing evidence. A failed, interrupted or incomplete scan must never imply that every unclaimed key is free. Offer **Retry**. A binding scan failure must leave Frameworks, Mod Files and Play usable.

### Search boundaries

- Start at the selected runner executable's directory. Walk eligible subdirectories, including custom mod folders. Add the effective Mods, Plugins, Scripts, native-loader and nested ScriptHook VI roots even when redirected. Deduplicate overlapping paths using existing Windows path rules. Never hardcode `%LOCALAPPDATA%\vodka`.
- Cover settings in the runner root and under mod folders. Support INI/CFG, JSON, plain TOML, simple XML, Lua/Luau and recognized local control tables or README sections. Read only explicitly recognized entries in existing loader evidence. Skip arbitrary logs, binaries, archives and unrelated text. Never evaluate Lua, shell commands, templates, XML entities or external references.
- Prune cache, generated assets, vendor runtimes, downloads, staging, backups, installer remnants and example trees **before descent**. The investigated runner had about 278,000 files, under 4,000 outside its cache, and 62 example scripts. Libraries and language packs cannot register actions solely because they mention a key. Report recognized disabled providers separately.
- Use the [snapshot safeguards](../crates/core/src/installation/snapshot.rs) for links, junctions and reparse points, with narrower text limits. Stay out of save data, game assets, arbitrary external profiles and portable app trees. Honor only the runner and validated loader roots. A redirected root must not grant access to its parent.
- Start with depth 24, 50,000 visited entries after pruning, 2 MiB per candidate, 32 MiB combined text and 4,096 resulting actions per pass. Bound parser depth, line length and malformed input. Apply limits while reading. Distinguish intentional exclusions from skipped relevant candidates. Surface truncation, unreadable files, changing inputs and inventory gaps without exposing file contents.

## Step 3 — Identify actions and explain the evidence

Return one typed report for the active installation. Keep parsing and conflict decisions in Rust so the page and sidebar agree.

| Record | Required fields |
| --- | --- |
| Report | Installation ID, location fingerprint, revision, scan time, completeness, checked and skipped counts, warnings, actions, conflict groups and unresolved key count. |
| Action | Stable ID, provider and project ID if known, display label, loader, action, F-key, normalized modifiers, context, enablement, confidence, active or default value, and evidence references. |
| Evidence | Runner-relative path or approved root token, line or field selector, short sanitized binding value, source type, provider version when known and reason for the conclusion. Retain hashes in Rust for review validation. |
| Conflict group | Base key, participating actions, relevant modifiers and contexts, classification, plain-language explanation, decision fingerprint and reviewed state. |

1. **Attribute the provider.** Match exact inventory paths, framework components, installation records and canonical project links before using names. Honor custom project names. A loose file can appear as **Unlinked** with a path. Do not create project links automatically. Keep evidence from plugins, scripts and the runner distinct even when they share a project.
2. **Recognize actual bindings.** Use small format-specific readers. Parse settings such as known `toggle_vk` fields, named hotkeys and straightforward script constants referenced by recognized input calls. Support `F4`, `VK_F4`, `0x73` and decimal `115` in the appropriate input context. Track Ctrl, Shift and Alt when explicitly present. Preserve the original spelling and distinguish a bare key from a modifier check. Ignore unrelated numbers, localization strings, comments, sample snippets and other projects' compatibility instructions.
3. **Resolve one action at a time.** Prefer a validated effective setting or applicable saved override over a default for the same action. Follow the provider's rules for disabled values and overrides. A recognized literal input check is strong evidence of a declared key. A default with unresolved persistence stays **Default · may differ**. For unsupported expressions or ambiguous owners, show **Needs verification** with a reason. Never guess a key from binary strings.
4. **Supply offline defaults sparingly.** Use structured local help and a small, version-scoped set of reviewed built-in mappings for recognized runner and framework builds. Gate mappings on the installed component and applicable mode. Include provenance and a rule version. Unknown versions do not inherit authoritative defaults. No network fetch or change to catalog trust.
5. **Deduplicate by provider, action and effective binding.** Merge repeated evidence and keep overridden defaults available in the drawer. Preserve genuinely separate actions on the same key. Do not treat a loaded module as proof that a key fired. Show what VIsta could not inspect, including compiled-only mods with no readable settings.

## Step 4 — Classify overlaps and remember decisions

Compare active or plausibly active actions on the same base key. Check modifiers, activation gates, loader state and context before assigning severity. Ignore disabled actions and superseded defaults in conflict calculations.

| Label | Rule | Sidebar count |
| --- | --- | --- |
| **Conflict** | Two independent, well-supported assignments can respond to the same input in an overlapping context. | Yes |
| **Possible conflict** | Two credible actions may overlap, but the effective key, enablement, modifier handling or context is uncertain. | Yes |
| **Contextual overlap** | Known conditions keep the actions apart, such as mutually exclusive menu states. | No |
| **Reviewed** | The player chose **Keep both** for this exact overlap. Keep the underlying explanation visible. | No |

- Never assume that a bare F5 handler ignores Ctrl+F5. Distinct, explicitly exclusive chords can coexist. Unknown modifier handling yields a possible overlap. Unassigned keys, generic documentation mentions and ambiguous text alone cannot generate warnings.
- Count **distinct unresolved function keys**. Three overlapping F10 actions count once. Show every participant in the drawer. With independent groups on one key, reviewing one leaves the key counted if another group still needs attention.
- Offer **Keep both** for two actions, **Keep all** for a larger group and **Reopen** under Reviewed. A decision acknowledges the overlap without changing runtime behavior. Never offer automatic reassignment or disabling.
- Follow [duplicate conflict review](../crates/core/src/inventory/conflicts.rs) and [its command handler](../app/src-tauri/src/inventory.rs). Keep separate, versioned records in VIsta's profile under `reviewed-key-bindings/<install-id>.json`. Use a deterministic fingerprint over the installation, resolved roots, sorted participants, provider identities, source paths and relevant content hashes, loader state, effective bindings, contexts and rule revision. Exclude timestamps, UI order, labels and unrelated scans.
- Accept only installation ID, current revision, group ID and an allowed decision in `review_key_binding`. Revalidate the active game, evidence and affected group in Rust, check the tracking lock and write atomically. Reject stale actions with a rescan prompt. Show no optimistic success on a failed write.
- Reopen changed groups on the next complete scan, including after an update, file replacement, new claimant, key change, moved path or loader change. Expire absent groups only on a successful complete scan. Partial scans cannot erase prior decisions or suppress new evidence. Handle corrupt review storage visibly without overwriting it.

## Step 5 — Build the Key Bindings page

Add **Key Bindings** immediately below **Mod Files** in [App.tsx](../app/src/App.tsx), using a keyboard icon and a localized badge for unresolved keys. Keep the collapsed sidebar, tooltips, current-page indicator and game controls usable. With no selected game, show **Add Game** and no count. Keep Mod Library browsing available.

### Keyboard and list

- Start with F1–F12 in three groups of four. Wrap into readable rows as space narrows. Each key shows its label, action count and status icon. Selecting it filters the list. Selecting it again clears that key. Support Tab, Enter and Space, with visible focus and accessible labels. Physical F-keys remain untouched.
- Use the existing theme tokens in both themes. Grey means **No known assignment**, green a mod assignment, blue a runner or framework assignment, amber a possible overlap, coral a conflict and lavender a reviewed overlap. Add text or symbols for every state, including contextual and incomplete results. Unresolved severity takes priority over provider colour.
- Provide **All**, **Conflicts**, **Available**, **Configurable**, **Read-only** and **Reviewed**, plus a way to include inactive entries. Conflicts includes definite and possible issues. Available lists keys with no known assignment in the scanned scope. Suppress free-key recommendations when coverage is incomplete. A configured runner shortcut or credible unresolved default is not a free key.
- **Configurable** means VIsta knows where the player can change the key, for example in the provider's own menu. Show guidance only. **Read-only** covers fixed or unknown controls. Reserve an actual **Edit** action for Preview 30.
- Search by key, project, action or source using the title-bar search. Combine search, filter and key selection. Make counts explicit about keys versus actions. Sort naturally by key and then project. Show key or chord, project, action, evidence type, confidence and status. Provide **Clear filters**, **Rescan**, empty, partial and error states.

### Evidence drawer

Use the interaction and focus behavior of the [project drawer](../app/src/components/ProjectDrawer.tsx). Show the selected assignment, known default, evidence and source location, context, applicability, and all other claimants for that key. Explain the warning and available review actions. Make guidance for an in-game setting distinct from a confirmed value. Avoid rendering executable links or whole configuration files.

Preserve the filter, selected key, scroll position and focus on close. Support Escape, a docked drawer on wide screens and a modal on narrow screens. Translate all new controls, states, evidence reasons and errors into English and Dutch. Keep other pages and card layouts unchanged.

## Step 6 — Integrate refresh and failure handling

- A rescan should update the keyboard, filtered rows, review drawer and sidebar from the same report. Preserve the viewed key when possible. Close the drawer with an explanation if its action disappears. Never carry selections or results across games.
- Reuse cached project names and existing local installation evidence. Refresh display labels after renaming a mod without changing review identity. Do not consume GitHub or GTA Hub quota, fetch READMEs or scan linked application directories.
- Give relevant skipped content a coverage summary. Show disabled providers only on request. Label an unrecognized compiled component **Bindings unknown**. Never claim that an unassigned key is guaranteed safe.
- Check the scan on a synthetic runner with a large cache and nested mod folders. Record elapsed time, candidate count, bytes read and skipped reasons for initial and repeat scans. Verify that the cache subtree is pruned, repeated renders share one scan, and navigation remains responsive.

## Step 7 — Acceptance matrix

Add isolated Rust fixtures, frontend unit tests and a `scripts/preview-key-bindings.mjs` scenario group to the existing [offline Edge harness](../scripts/test-preview-network.mjs). Include it in the default suite and expose `--key-bindings` for focused runs. Prefer stable, semantic selectors over sidebar indexes. Mark a check passed only after observing its expected result.

| ID | Fixture or action | Pass condition |
| --- | --- | --- |
| KB01 | No game, game A, game B and a delayed response from A | Add Game works. Results, drawer, counts and reviews cannot leak across games. |
| KB02 | Runner root, redirected folders, nested native plugins and duplicate paths | Every eligible file is counted once under the correct loader and project. A loose mod stays unlinked. |
| KB03 | VISE JSON with `115`, INI with `0x73`, explicit `VK_F4` and Luau with `F4` | All normalize to F4. Unrelated numbers and a reload key of 145 create no F-key entries. |
| KB04 | Status HUD F12 default, a valid override, an unknown preference and a disabled developer setting | One effective action when known. Unresolved defaults are labelled. Disabled controls never raise conflicts. |
| KB05 | LootGoblin input call, comments, caption, runner F10 and VISE hub default | One tracker action. One possible F10 warning with three participants and clear sources. No claim that all fired. |
| KB06 | Two enabled F6 handlers, Ctrl+F6, Shift+F6 and mutually exclusive contexts | Matching active handlers collide. Exclusive chords and contexts do not inflate the warning count. Unknown gating stays possible. |
| KB07 | Examples, libraries, translations, backups, disabled scripts, documentation about a different mod and compiled-only files | No phantom active assignments. Unsupported providers appear in coverage details. |
| KB08 | Keep both, keep all, restart, rename, reopen and two groups on one key | Decisions survive restart and display-name changes. Reopening restores the count. An outstanding group keeps its key counted. |
| KB09 | Change owner file, move a plugin, alter a binding, switch loader, add a claimant or change runner location | The affected review is no longer applied. Unrelated decisions remain valid. A stale command cannot persist a decision. |
| KB10 | Junction loop, inaccessible folder, malformed text, large cache, truncated read and scan limit | Bounded scan, no escape, no false all-clear and no lost reviews. Retry restores complete coverage after repair. |
| KB11 | Tracking in progress, failed write, corrupt review file or changed evidence during review | No lost profile data or false success. User gets a recovery action. Plugin-conflict reviews remain separate. |
| KB12 | Search, all filters, keyboard selection, clear, rescan and drawer interactions | Map, counts and list agree. Filters survive closing the drawer. Full keyboard navigation works in both themes, both languages, collapsed navigation and narrow layouts. |
| KB13 | Offline first launch and repeated navigation | No added network calls, key interception, game launch or configuration changes. No duplicate scan per revision. Capture cold and warm scan measurements. |
| KB14 | Preview 27 regression fixtures and before/after hashes | Existing mod filters, ZIP import, staging approval, tracking, loader reviews, portable apps, recovery and Play pass. Only authorized VIsta review records change in the key-binding fixtures. |

## Step 8 — Build, verify and hand off

Run these steps **during implementation**. Preview 27 recorded 113 frontend tests and 117 offline Edge scenarios. Preserve their coverage and report the new counts. Include the full Rust workspace checks and list opt-in tests separately.

1. Update the workspace and app versions and lockfiles together. Verify Tauri reports `0.1.0-preview.28`. Follow the [Windows build instructions](../README.md), keeping previous builds and the existing signing and catalog configuration intact.
2. In an isolated fixture environment, run the following from the repository root. Stop and resolve any failures before continuing. Use the existing pinned diagnostics preparation workflow.

```powershell
$env:CARGO_TARGET_DIR = Join-Path (Get-Location).Path 'target\preview-28'
node scripts/prepare-diagnostics.mjs
cargo fmt --all --check
cargo clippy --workspace --all-targets --locked -- -D warnings
cargo test --workspace --locked --no-fail-fast
Set-Location app
npm.cmd ci
npm.cmd run lint
npm.cmd test
npm.cmd run build
Set-Location ..
node scripts/test-preview-network.mjs --key-bindings --screenshots --report-all
Set-Location app
npm.cmd run package:windows
Set-Location ..
node scripts/test-preview-network.mjs --report-all
node scripts/test-preview-resources.mjs
git diff --check
```

3. Verify the Windows x64 product version, signing status, embedded frontend assets, licenses, diagnostics and extracted package contents. Compare the tested frontend hashes with the packaged build. Copy the versioned installer and portable ZIP from `dist/` with their checksum files. Verify each SHA-256. Leave the installer unexecuted.
4. Add `docs/preview-28.md` and update the README with the new page, evidence levels, example F10 review, reopening a decision, limited coverage and the boundary between guidance and editing. Use synthetic screenshots for the overview, conflict drawer, Reviewed state, partial scan and narrow light theme.

### Expected handoff under `target/preview-28/`

- `release/gtavista.exe` with licenses and diagnostics
- `packages/GTA-VIsta_0.1.0-preview.28_x64-setup.exe` and its `.sha256`
- `packages/GTA-VIsta_0.1.0-preview.28_x64-portable.zip` and its `.sha256`
- `screenshots/`, `logs/`, `SHA256SUMS.txt` and `verification.md`

**Completion gate** — record KB01–KB14 outcomes and evidence, command results, limitations, skipped checks and verified artifact paths. Resolve required failures before completing the Goal. Distinguish simulated detection from behavior observed in a running game. Leave the live profile, runner, game, mods and earlier preview builds untouched.
