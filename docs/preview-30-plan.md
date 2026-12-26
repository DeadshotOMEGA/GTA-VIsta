# GTA VIsta Preview 30 implementation plan

**Target** · Windows x64 · `0.1.0-preview.30` · **Status** · Implemented locally · [User guide](preview-30.md)

[Approved design and all 38 decisions](key-bindings-design.md) · [Glossary](../GLOSSARY.md) · [Issue #2](https://github.com/DeadshotOMEGA/GTA-VIsta/issues/2) · [Preview 28 Key Bindings](preview-28.md) · [Preview 29 Project Details](preview-29.md)

A player can record a shortcut they noticed, search a project's README for instructions, compare the evidence with local settings and safely change a supported key. Recording an observation and accepting documentation leave the mod's files unchanged. Configuration writes require a separate preview and explicit confirmation.

## Step 0 — Set the Codex Goal

When the user requests implementation, read this plan, the approved design and `target/preview-29/verification.md`. Before editing code, use the Goals tool to check the current goal. Resume work on a matching active goal or create the following goal when none is active. Preserve any unrelated unfinished goal. For this delivery, the goal was activated before implementation. The local acceptance record is in `target/preview-30/verification.md`.

> Deliver GTA VIsta Preview 30 locally for Windows x64. Implement all 38 decisions in docs/key-bindings-design.md using Steps 1–8 of docs/preview-30-plan.md. Support per-game observations, on-demand version-aware README searches, reviewed documentation, accurate conflict and discrepancy handling, guarded single-binding edits, backups, undo, recovery, update protection and HTML, CSV and JSON exports. Keep local scanning offline and preserve existing profiles, reviewed overlaps and Project Details. Verify KB30-01 through KB30-24 and complete Step 10. Deliver the executable, unsigned installer, portable ZIP, checksums, guide, screenshots and verification report under the specified paths. Use isolated fixtures. Leave the user's live games, mods, profile, launchers and earlier builds untouched. Do not install, publish, start the game or implement Preview 31.

Track the acceptance IDs and record evidence as work proceeds. Complete the goal only after required checks and deliverables have been verified. Document any remaining blocker or untested optional integration honestly.

## Step 1 — Establish the baseline and release boundary

1. Inspect `git status --short`, including untracked source, tests and documentation. Preserve the existing worktree. Check the Preview 29 manifest and record any pre-existing failures before changing behaviour. The [previous guide](preview-29.md) and local verification report are the regression baseline.
2. Use an absolute `CARGO_TARGET_DIR` at `target/preview-30` for every Rust and Tauri command. Create separate `fixtures`, `tmp`, `logs`, `screenshots` and `packages` subfolders. Isolate test profiles, game roots, backups, browser data, destination files and network responses. Never point test writes at the installed VODKA tree, aVIary or a real VIsta profile.
3. Synchronize `Cargo.toml`, workspace package entries in `Cargo.lock`, `app/package.json` and the root entries of `app/package-lock.json`. [Tauri](../app/src-tauri/tauri.conf.json) reads the app version from package.json. Preserve the app identifier, profile location, catalog trust and existing dependency pins unless a documented change is needed.
4. Retain [local discovery](../crates/core/src/key_bindings.rs), the active game's validated roots, scan limits, loader eligibility, inactive files and reviewed overlaps. Keep Play, staging, tracking, portable apps, project linking, source refresh and language/theme preferences working. Keep Mod Lists hidden.
5. Preview 30 manages **F1–F12** with supported Ctrl, Shift and Alt combinations. Broader input support, automatic repository-wide discovery, scanning external portable app settings and pre-install conflict warnings are now planned for Preview 32, following [Preview 31 project review](project-review-design.md). Keep script and binary editing, automatic reassignment, bulk edits and export imports out of this release.

## Step 2 — Separate an action from the evidence for its current key

**Decisions 1, 5, 11–14, 21–24, 29–30, 37–38**

Extend the [Rust scanner](../crates/core/src/key_bindings.rs), [review rules](../crates/core/src/key_bindings/review.rs), [Tauri runtime](../app/src-tauri/src/key_bindings.rs), [API types](../app/src/api.ts) and [binding queries](../app/src/hooks/data.ts) together. Keep the scanner read-only. Separate scan data, saved player choices, network lookups and file changes.

| Record | Identity and purpose |
| --- | --- |
| Action | Use the installation, stable project or provider identity, component and action identifier. Preserve a unique association with the setting or source. Exclude the current key, display name, active state and release number from the durable identity. |
| Evidence | Keep source, action, value, context, activation state, version, owner, selector or section and confidence. Distinguish Configured, Declared, Observed, Documented, default and uncertain evidence. Keep raw file proofs in Rust. |
| Observation | Assign a persistent record ID. Store game, chosen owner or unknown, action, modifiers, context, notes, date, version when known and verification or archive status. Allow a later owner correction. |
| Documentation | Keep a project and source revision with accepted findings, source anchors, instructions and last check time. Separate cached search results from accepted evidence and from each game's current assignment. |
| Confirmation and history | Store the evidence a discrepancy decision applies to, the player's preferred binding and successful changes by game and action. Keep timestamps, before and after values, file identity, version, backup reference and outcome. |
| Edit proposal | Associate a short-lived proposal with the active installation, location fingerprint, report and record revisions, action, source identity, original bytes digest, proposed key, affected owners and conflict result. |

- The current action ID includes the chord and enablement. Keep volatile scan IDs for validating a particular report. Use the durable action identity for observations, history, reapplication and drawer selection. For a loose file use its validated location and evidence of identity. Ambiguous moves or replacements require reassociation. Never infer identity from a display label.
- Use versioned, bounded records under VIsta's profile. Separate per-game player data and durable backups from the shared README cache. Reuse [atomic JSON persistence](../crates/core/src/config.rs). An absent record is empty. Preserve unreadable, unsupported or damaged records and explain which operations are unavailable. Avoid destructive migration or background rewrites.
- Preserve existing `reviewed-key-bindings/<install-id>.json` decisions for unchanged groups. Retain compatible fingerprints or map an old fingerprint only when its exact evidence still matches. Changes in participants, effective bindings, loader, source or relevant evidence reopen affected reviews. A cosmetic rename or note edit alone should preserve a decision.
- Assemble one report in Rust before classification. Invalidate the revision-only runtime cache when player records or accepted documentation change. Carry the updated revision through React Query. Reject stale responses after a game switch, folder change or newer request. Register narrowly scoped commands in [the desktop bridge](../app/src-tauri/src/lib.rs). No caller-supplied write path, file contents or claimed checksum may authorize an edit.

**Exit check** · A Preview 29 profile opens without losing reviews. Rebinding, renaming or temporarily disabling a mod preserves its association with the player's records. Previewing a change cannot prune reviews.

## Step 3 — Record observations and reconcile competing evidence

**Decisions 9–14, 17–18, 20–23, 26–27, 29–30, 37**

1. Build a searchable owner list from the active inventory, installed projects, frameworks, runner, linked portable applications and unlinked mod files. Reuse [project identity handling](../app/src/manage.ts) and [inventory associations](../app/src/hooks/inventory.ts). Include projects with zero discovered actions. Exclude download-only and staging-only entries. Support **Unknown project** and later linking without altering project or file links.
2. Allow adding, editing and deleting a personal observation while playing. Accept a function key, modifiers, action, optional notes and one of Always, During gameplay, While a menu is open, Under specific conditions or Unknown. Stamp the game, date and known installed version. A player report does not certify full coverage of a compiled plugin.
3. Match by project, component and action before comparing chords. Merge identical evidence once, preserve distinct actions, ask about ambiguous matches and keep the underlying sources visible. A verified local setting supersedes documentation. Observations supersede fallback defaults. Leave script conditions and provider overrides intact.
4. For observed F3, configured F4 and default F12, show **one action** and a **Binding discrepancy**. Reserve F3 and F4 while unresolved. Show F12 as the default only. Offer **Confirm F3**, **Confirm F4** and **Investigate later**. Remember the resolution until the relevant configuration, installed version or observation changes. A confirmation changes only VIsta's records.
5. Disable and reactivate observations with the owner. Preserve them through partial scans, missing folders, restarts and renames. Archive only after reliable removal evidence. Offer restoration and verification on reinstall. After a confirmed version change, reconfirm matching saved settings, otherwise retain a possible assignment and offer **Still correct**.
6. Reclassify independent active actions by key, modifiers and activation context. Preserve Conflict, Possible conflict, Contextual overlap and Reviewed semantics. Uncertain observations and accepted documentation alone can support a possible overlap. Bare F6 versus Ctrl+F6 remains uncertain unless behaviour is known. Keep separate contexts distinct. Count each unresolved base key once and never count a discrepancy against itself.
7. Exclude disabled assignments, alternatives and superseded defaults from availability calculations. Include active observations, unresolved candidate keys and applicable accepted documentation. Withhold availability, suggestions and new overlap decisions during partial scans. Keep **Keep both**, **Keep all** and **Reopen** separate from confirmation of an edit. Recompute the report after each accepted record change.

**Exit check** · A player records an unknown F8 action, associates it with an installed mod, sees one possible conflict, reviews the overlap and finds the same record after restart. Another game sees none of those decisions.

## Step 4 — Search one project's README on demand

**Decisions 33–38** · [Worked Save Manager example](key-bindings-design.md#worked-example--gta-6-enhanced-save-manager)

- **Fetch.** Resolve the selected canonical GitHub or GTA Hub project using [forge support](../crates/core/src/forge.rs). Parse the fragment before normalizing URLs. Validate the host, owner and repository against the selected project and configured aliases. Reject mismatches with a useful message. A pasted location never changes project links or provides an arbitrary network destination.
- **Select the version.** Prefer a verified matching tag for the installed project. A different release selected in Project Details must not change the installed-version search. If there is no usable match, label the default branch, reason and last check date. Preserve the source revision on accepted evidence.
- **Cache.** The [Preview 29 reader](../crates/core/src/framework_online.rs) stores extracted guidance. Keep a separate bounded searchable Markdown cache keyed by repository and revision, using the existing 512 KiB response limit, UTF-8 checks, 24-hour freshness convention and [provider cooldowns](../docs/source-refresh.md). Reuse requests and search locally. Preserve the previous good copy and expose its age on network or rate-limit failures. Without a copy, show Retry and keep manual entry available. Never send search text to a search API, log it or enqueue it for retry.
- **Locate.** With an empty input or the project root, search the whole document. Support a section URL, heading, passage, filename or exact key token. Match GitHub-style anchors, repeated headings, case, punctuation, backticks and whitespace. Keep original locations for citations. Distinguish F1 from F10. Rank the requested section first and let the player choose among several matches.
- **Extract.** Reuse [heading and section handling](../crates/core/src/framework_online/guidance.rs) before installation filtering. Recognize combined headings, nested sections, expandable content, key-first and action-first tables, lists, prose and fenced configuration examples. Follow related controls, settings, installation, usage, commands, troubleshooting, compatibility and known-issues sections. Preserve modifiers and conditions. Treat code as inert examples. Avoid attributing suggested alternatives, logs, troubleshooting repetitions or another project's shortcuts to this mod.
- **Review.** Group the preview into Documented bindings, Configuration, Potential conflicts and Alternative keys. Include action, source heading, revision or branch, source link, instructions and **View README**. Keep unsupported keys and controllers informational. Render bounded text safely using validated links. A filename in instructions cannot grant filesystem access.
- **Accept.** Only **Add selected bindings** persists checked assignments. Verify the project and search result revision before accepting. Reconcile through Step 3. Remember successful headings and anchors, selected findings, filenames, instructions, version and timestamp per project. Keep pasted text temporary. Offer **Check README again** after updates. No background repository sweep.

**Exit check** · Both the `#controls--hotkeys` link and the copied Configuration heading find F2 and F8 once each. The INI example explains how to configure them. F4, F6 and Insert remain alternatives. A default-branch-only feature stays distinct from v4.1.1. No keyboard state changes until acceptance.

## Step 5 — Build a lossless single-binding editor

**Decisions 1–6, 15, 17, 19–20, 24**

The [discovery parser](../crates/core/src/key_bindings/parse.rs) flattens fields and can merge duplicate keys or synthesize modifiers. Its `configurable` flag means the provider has a setting. Add a separate eligibility check and a format-aware reader for edits. Return **Edit in VIsta**, **Configure in mod** or **Read-only**, plus the reason for a temporary block.

| Candidate | Allowed change | Reasons to decline direct editing |
| --- | --- | --- |
| Recognized INI or CFG | Replace the one original key value within the validated section and field. Preserve supported notation, quoting, casing, spacing, comments, encoding, BOM and line endings. | Duplicate section or key, uncertain owner, ambiguous numeric field, unsupported encoding or syntax. |
| VISE Menu | Match the installed component and existing numeric `ui.toggle_vk` in `vise-menu-settings.json`. Round-trip F4 as 115 and F3 as 114. | Wrong type, ambiguous path or unsupported modifier. An Insert value such as 45 is outside the editor's range. “Insert / F4” alone cannot establish a reset value. |
| Status HUD | Resolve the single applicable saved `menu_key` or nested `menu_key.key` and validate the provider's override and default rules. Support proven JSON and INI layouts. | Multiple saves, missing field, invalid override, incompatible schema or a script default alone. Leave the Luau file intact. |
| Other JSON, TOML, XML, scripts, DLL and ASI | Show evidence, provider instructions where known and observation controls. | JSON needs a supported project-specific layout. The other formats have no direct writer in this preview. |

1. Read the original file afresh, bound its size and parse a unique raw value location. Reject duplicate or ambiguous tokens even if discovery produced a single row. Retain supported inline modifiers. Allow adding or removing modifiers only when the provider supports that representation. Reject unsupported or split-field edits that cannot be proven safe. Never silently drop modifiers or create missing keys.
2. Generate proposed bytes in memory. Require a parse round trip to the requested chord and byte equality outside the intended value. Preview the action, location, current and proposed keys, stored values, shared owners and resulting conflicts. Avoid exposing unrelated configuration contents.
3. Simulate replacing the current assignment, excluding its previous key. For a disabled mod, preview the conflicts it would have if enabled and leave it disabled. Rank unassigned keys, supported conflict-free modifier combinations and then contextually separate keys with explanations. Selecting a suggestion fills the editor only.
4. Allow available keys, explain contextual overlaps and require deliberate confirmation for possible or definite conflicts. Recompute the conflict result at save time. A changed result requires a fresh preview. Apply one binding per operation. A save never accepts an overlap on the player's behalf.

## Step 6 — Protect writes, backups and recovery

**Decisions 4, 6–8, 16, 20, 22–25, 29–31**

Use the guarded mutation pattern in [inventory conflicts](../crates/core/src/inventory/conflicts.rs) and the recovery model in [file transactions](../crates/core/src/tx.rs). Apply the same safeguards to Save, Undo, Restore default, history restoration, Reapply and whole-file recovery.

1. **Revalidate.** Serialize changes with the current session and existing file operations. Recover pending transactions, check active installation, roots, fingerprint, revisions, ownership, Safe Mode, complete scan, tracking including pending review, game and affected processes. Resolve the file and provider again. Check the current bytes against the preview immediately before replacement. Reject stale, unauthorized, linked or redirected targets and read-only or locked files. Never follow a junction into another profile or a protected manager tree.
2. **Check ownership.** Identify affected games and projects from known paths, inventory and ownership records. Show **Shared configuration** and list affected owners. Permit a write only when the exact setting and effects are known and all affected installations are safe. Leave managed payloads without a verified mutable setting under existing ownership rules. Never silently revise installed payload hashes, project links or installation history to make evidence agree.
3. **Back up first.** Keep a verified original and the 20 most recent pre-change copies for each game and file under a dedicated profile directory. Store version, file identity, digest and time alongside each backup. Keep backups outside transient transaction trash and scan roots. Block a write on backup failure. Rotate only after successful commit, retaining the original and any pending recovery dependency.
4. **Commit and verify.** Journal the intent and stage exact bytes for safe replacement. Preserve file attributes and access controls. Recheck the target, replace, read back and validate the resulting action and unrelated bytes. Commit change history only for verified success. On interruption reconcile the recorded before and after digests before retrying or rolling back. Preserve evidence and require review if another writer changed the file. Never overwrite a later external edit during recovery.
5. **Refresh.** Invalidate affected report, inventory, installations and project queries, then rescan. Show verification failures clearly. After success follow the durable action to its new key. Keep lightweight per-game history until explicitly cleared, independently of backup rotation.
6. **Restore.** Undo and history restoration patch only the selected field. Preserve subsequent unrelated edits. If that key changed too, require a new comparison. Show Restore default only for a verified applicable default. Whole-file recovery is a separate action with a file comparison, version warning where applicable, backup and explicit consent. Block known incompatible formats.
7. **Protect customizations.** Compare a remembered choice with a fresh setting for the same owner and action. Say **Binding changed after update** only with a confirmed newer installed release. Otherwise show **Binding changed outside VIsta** or **Binding could no longer be located** as appropriate. Offer **Reapply**, **Keep current** or **Review** where applicable. Reapply always goes through preview and validation. Never silently rewrite or recreate a setting.

**Exit check** · Failure injection before backup, after staging, during commit and on restart leaves a recoverable record. A changed graphics preference survives a key-only undo. A mismatched file or missing field cannot be overwritten by a stale proposal.

## Step 7 — Connect the desktop experience

**Decisions 1, 3–5, 9–12, 15–18, 20–21, 26–27, 33–38**

- Extend [Key Bindings](../app/src/screens/KeyBindings.tsx), [selectors](../app/src/keyBindings.ts), [styles](../app/src/styles/keyBindings.css) and [translations](../app/src/i18n/keyBindings.ts). Preserve the F1–F12 board. Use **All**, **Conflicts**, **Available**, **Editable**, **Configure in mod**, **Read-only**, **Observed**, **Needs review** and **Reviewed** with a separate **Include inactive** checkbox. Source badges and editing capabilities are independent.
- Keep the sidebar badge for distinct unresolved keys. Add a separate amber count and **Review** shortcut for discrepancies, changed or missing customizations and observations requiring verification. Retain a route to a missing setting through saved records even when no live action row exists.
- Use a shared **Add Binding** form beside Rescan, from a selected key and from the project's Key Bindings section. Preselect the key or project where known. Expose **Edit observation** and **Delete observation** distinctly from configuration writes. Include a project picker for the zero-binding case.
- Reuse [DrawerFrame](../app/src/components/ProjectDrawer.tsx) and integrate both catalog and locally linked paths in [ModPage](../app/src/screens/ModPage.tsx). Place project shortcuts with Current Installation. Offer **Search README** beside the optional clue input in both project and binding views. Preserve release selection, guide shortcuts, tracking controls, scroll position and return focus. Project browsing remains usable without a selected game. Require a game for personal records or file changes.
- Order the action drawer as identity, key and status, editor or configuration guidance, suggestions, conflicts, Source & Evidence, Change History and explicit save controls. Show the reason when saving is blocked. In [App.tsx](../app/src/App.tsx), handle an intentional key change before the stale selection check. Follow F4 → F3 without losing the drawer or leaving its old key filter active.
- Listen for a key only during focused **Press a key** capture. Ignore repeats, cancel on blur and let Escape cancel capture before closing the drawer. Preserve Ctrl+K and normal function-key behaviour outside capture. Support mouse and keyboard selection, accessible names, visible focus, non-colour status cues and English and Dutch in both themes.

## Step 8 — Expose backup management and exports

**Decisions 7, 16, 25, 28, 31–32**

Under [Settings → Storage](../app/src/screens/Settings.tsx), show backups for the selected game, the protected original, recent copies, dates and versions. Provide **Open backup folder**, recovery preview and clearly separated history clearing. Reuse Step 6 for all recoveries.

Offer **Export bindings** from the Key Bindings page. Show scope, game and record count before saving. Use a native Save dialog controlled by the desktop bridge. Restrict writes to the selected export destination and format. Cancel without writing, handle existing destinations explicitly and report disk errors. Keep personal paths, backup contents and unrelated configuration values out of default exports.

| Format | Default | Verification |
| --- | --- | --- |
| HTML | All active bindings, optional current view | Self-contained printable keyboard reference with escaped text, no scripts or remote requests. |
| CSV | Current filtered view, optional all active | Match the displayed filters and sort. Quote embedded punctuation and line breaks, preserve Unicode and neutralize spreadsheet formulas. |
| JSON | Full selected-game backup regardless of view | Include a schema version, inactive and archived observations, customization preferences and applicable source information. Validate by parsing the result in tests. No import command. |

Include project, key and modifiers, action, activation context and conflict state where applicable. Capture the current view consistently, including the separate Available list. Do not export another game's data on a selection change.

## Step 9 — Verify the approved decisions

Write focused failing cases alongside each feature, then verify the combined behaviour. Extend the [Rust fixtures](../crates/core/src/frameworks/tests/bindings.rs), [frontend tests](../app/tests/key-bindings.test.mjs), [Key Bindings Edge scenarios](../scripts/preview-key-bindings.mjs) and [Project Details scenarios](../scripts/preview-project-details.mjs). Use synthetic providers, two installations, a fake running-process check, local HTTP responses and isolated file trees. Exercise actual Rust writes only inside disposable fixtures.

Retain the intent of all 142 Preview 29 offline scenarios, including 13 Key Bindings and 12 Project Details checks. Update the old **Configurable** filter assertions to check the three new capabilities. Register new cases in the focused and full [Edge harness](../scripts/test-preview-network.mjs), including its screenshot selection. Record actual totals and explain changed expectations.

| ID | Decisions | Required evidence |
| --- | --- | --- |
| KB30-01 | 1, 5, 14, 29 | Open a legacy profile, switch games during a delayed result and restart. No cross-game data, lost reviews, rewritten original records or stale command success. |
| KB30-02 | 9, 10, 11, 18 | All three entry points prefill correctly. Pickers include an undetected installed mod and unknown owner. Add, relink, edit and delete while playing without touching mod files. |
| KB30-03 | 12, 13, 14, 22, 30 | Rename, disable, re-enable, update, partial scan, uninstall and reinstall. Confirm matched observations, retain uncertain ones, archive only proven removals and offer restoration. |
| KB30-04 | 13, 21, 29 | Status HUD observed F3, configured F4, default F12. Show one discrepancy, reserve both plausible keys, keep or defer a choice, reopen only after relevant change. Distinct actions remain separate. |
| KB30-05 | 5, 12, 17, 27 | F10 with three claimants, two independent F6 groups, modifier and context cases. Confirming a save leaves reviews open. Counts, Keep both, Keep all, Reopen and partial scan restrictions hold. |
| KB30-06 | 1, 2, 19 | VISE numeric F4 → F3 and a unique Status HUD saved override round-trip. Insert, an absent override, multiple saves, an unsupported schema, scripts and compiled files stay protected. |
| KB30-07 | 3, 4, 19 | INI and CFG comments, BOM, CRLF, spelling, supported key formats and inline modifiers survive byte comparison. Reject duplicate fields, unrelated numbers, split modifiers and malformed inputs. |
| KB30-08 | 3, 15, 17, 18 | Click, capture, Escape, focus loss and ignored repeats. No global interception. Suggestions follow the agreed order and never save directly. |
| KB30-09 | 4, 5, 15, 20 | Preview the exact change, warn on collisions and follow F4 → F3 after save. Simulate a disabled mod's future conflicts without enabling it. |
| KB30-10 | 6, 24 | Game or affected app running, tracking or pending review, Safe Mode, ambiguous ownership, shared settings, stale revision, changed file, junction, protected root and lock. Unsafe saves fail with reasons. |
| KB30-11 | 6, 7, 16 | Simulate backup, replacement, read-back and journal failures, then restart. Original and recent backups remain usable. Test rotation beyond 20 copies and failed writes without false history. |
| KB30-12 | 7, 16, 25, 31 | Undo after a graphics edit preserves it. A new key edit gets a fresh comparison. Test history, known and unknown defaults, full restore warning, incompatible format block and backup folder controls. |
| KB30-13 | 8, 22, 23 | Separate a confirmed update, external change, missing setting and unchanged reinstall. Reapply only after a valid preview. Keep current resolves the prompt. No automatic writes. |
| KB30-14 | 26, 27 | All nine filters, inactive checkbox, F1 versus F10 search, review notice and independent sidebar badge. Missing settings remain reachable. Partial scans cannot offer available keys. |
| KB30-15 | 28, 32 | HTML, CSV and JSON scope defaults and overrides, inactive and archived records, Unicode, quoting, hostile text, formula-like cells, path exclusion, cancelled export, wrong game and write failure. |
| KB30-16 | 33, 34 | Both README entry points, zero local bindings, empty query, repo URL, anchor, copied heading, excerpt, filename, exact key, ambiguous matches and mismatched external links. |
| KB30-17 | 34, 35, 36 | Reproduce the Save Manager example with synthetic controls table and INI block. Both clues return F2 and F8 once, alternatives stay separate and the LarpMoreBetter tip creates no local assignment. |
| KB30-18 | 35, 36, 37 | Test aliases, key-first and action-first tables, nested headings, formatted modifiers, notes, other projects' shortcuts, hostile markup and unsupported controls. Source links and instructions stay accurate. |
| KB30-19 | 12, 13, 21, 37 | Search and cancel leave counts unchanged. Accept selected documentation, merge matching evidence, show a possible overlap and prefer a verified local key. No observation or writable setting is fabricated. |
| KB30-20 | 33, 38 | GitHub and GTA Hub fixtures cover a matching tag, labelled branch fallback, older selected release, changed source, cache reuse, offline copy, 403/429 cooldowns and retry. Remember locations without retaining pasted text. |
| KB30-21 | 9, 15, 33 | Project Details in both catalog and linked-only views. Verify deep links, no game, zero rows, return focus, tracking and existing guide navigation without changing release targets. |
| KB30-22 | 3, 15, 26, 27 | English dark and Dutch light at 960 × 620, 1280 × 820 and 1920 × 1080. Check narrow overlay and docked drawer, long labels, visible focus, keyboard navigation and overflow. |
| KB30-23 | 6, 14, 24, 30 | Compare fixture trees before and after preview, decline, export, observation, recovery and save. Only intended profile records, selected export or approved configuration changes. Verify scan limits, unchanged links, receipts and install history. |
| KB30-24 | 1, 26, 38 | Run all Step 10 checks on the release frontend. Verify previous coverage, executable, unsigned installer, portable archive, matching resources, checksums, screenshots and handoff. |

## Step 10 — Build, verify and hand off the Windows preview

Run from the project root during implementation. Use Windows x64, the pinned Rust toolchain, Node/npm, Microsoft Edge, 7-Zip and the existing diagnostics preparation workflow. Capture stdout, stderr and exit codes under `target/preview-30/logs`. Check each command's result before proceeding. Preserve prior preview outputs.

```powershell
$env:CARGO_TARGET_DIR = Join-Path (Get-Location).Path 'target\preview-30'
node scripts/prepare-diagnostics.mjs
cargo fmt --all --check
cargo clippy --workspace --all-targets --locked -- -D warnings
cargo test --workspace --locked --no-fail-fast
Push-Location app
npm.cmd ci
npm.cmd run lint
npm.cmd test
npm.cmd run build
Pop-Location
node scripts/test-preview-network.mjs --key-bindings --screenshots --report-all
node scripts/test-preview-network.mjs --project-details --report-all
Push-Location app
npm.cmd run package:windows
Pop-Location
node scripts/test-preview-network.mjs --report-all
node scripts/test-preview-resources.mjs
git diff --check
```

1. Hash the tested `app/dist` assets before packaging. Compare them with the rebuilt frontend, check embedded asset names and run the full suite on the final build. If assets differ, reconcile and retest the delivered version. Check changed and new untracked files as well as the tracked diff.
2. [Packaging](../scripts/collect-preview.mjs) writes the versioned NSIS installer, portable ZIP and checksum sidecars to `dist/`. [Inspect the packages](../scripts/test-preview-resources.mjs) without executing the installer. Check x64 metadata, product version, unsigned status, license notices, pinned diagnostics, archive entries, packaged executable and sidecar hashes. Copy only the matching Preview 30 files into the handoff folder.
3. Update [README](../README.md) and create `docs/preview-30.md` covering recording versus rebinding, supported settings, conflict review, the Save Manager example, source limitations, recovery and exports. Provide synthetic screenshots of the editor, observation, README selection, discrepancy, backup recovery, exports and narrow layout. Keep old guides available.
4. Record all KB30 results, links to evidence, actual suite counts, skipped opt-in tests, limitations and artifact hashes in `verification.md`. Distinguish mocked desktop and process behaviour, real writes to synthetic files and any checks that remain untested. Create and independently verify `SHA256SUMS.txt` over the deliverable payload, packages, sidecars, screenshots, report and final logs, excluding the manifest itself.

### Required contents of `target/preview-30/`

- `release/gtavista.exe` with adjacent licenses and diagnostics
- `packages/GTA-VIsta_0.1.0-preview.30_x64-setup.exe` and its `.sha256` sidecar
- `packages/GTA-VIsta_0.1.0-preview.30_x64-portable.zip` and its `.sha256` sidecar
- `screenshots/`, `logs/`, `SHA256SUMS.txt` and `verification.md`

**Completion gate** · All 38 decisions have acceptance evidence, KB30-01 through KB30-24 pass, the guide and final artifacts are accessible and verified, and no live profile, installation or earlier preview was changed. Report exact local paths and any remaining limitations. Stop after the local Preview 30 handoff.
