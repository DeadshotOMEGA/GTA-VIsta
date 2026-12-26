# GTA VIsta Preview 31 — Project Review and Release Identification

**0.1.0-preview.31** · Windows x64 · [Approved design, all 38 decisions](project-review-design.md) · [Issue #3](https://github.com/DeadshotOMEGA/GTA-VIsta/issues/3) · [Glossary](../GLOSSARY.md)

The primary example is RemoveStore. An exact DLL match identifies the published release even when the tag is simply `release`. Preview 32 retains expanded Key Bindings.

## Step 0 — Set the Codex Goal

Check for an active matching goal and resume or create it before application edits.

> Deliver GTA VIsta Preview 31 locally for Windows x64. Implement all 38 approved decisions in docs/project-review-design.md, including consistent release identification, Needs Review, reversible installation confirmations, installation completeness, guided repairs, source notification management, replacement release detection and verified reinstall tracking. Pass PR31-01 through PR31-20. Preserve existing profiles, game installations, project links, installation history, package receipts, reviewed conflicts and Key Bindings functionality. Produce and verify the executable, unsigned Windows installer, portable ZIP, checksums, screenshots, documentation and verification report. Use isolated test fixtures. Leave live games, mods, launchers, earlier previews and aVIary untouched. Do not install, publish or implement Preview 32.

## Step 1 — Baseline

Verify the Preview 30 handoff and preserve the worktree. Use absolute CARGO_TARGET_DIR at target/preview-31 with isolated fixtures, temporary files, logs, screenshots and packages. Synchronize Rust, npm and lockfile versions while preserving identifiers, storage, catalog trust, protections and hidden Mod Lists.

## Step 2 — Release identification

Decisions 3, 5–9, 14, 28, 34–35. Share Rust release identity and typed frontend evidence across Library, Installations, Frameworks, portable apps, tracking and Project Details. Preserve the original tag, date, source, selected asset ID, name, upload time, size and digests. Compare numeric and prerelease versions, then use designated latest and publication dates for ambiguous labels. Keep the selected release separate. Verify exact primary files or extracted payloads and exclude shared components. Show current, update, replacement, mixed, unknown, ahead or last known appropriately. Extend native selection and receipt checks. Preserve old stages and downloads when content changes and enable fresh transfers for uncertain matches.

## Step 3 — Project review

Decisions 1–4, 7, 10–14, 22–23, 27–29, 31–33, 37. Combine shared inventory, project links, package receipts, framework findings and installation evidence without per-card scans. Expose ReleaseIdentity, VersionEvidence, ProjectReview, ReviewIssue, ReviewDecision and SourceReview through Tauri and typed UI. Atomically persist decisions scoped to game, canonical project, component, paths, hashes and release. Retain history and reject stale actions. Preserve existing conflict decisions. Provide confirmation, manual version and release identification, modified installation, mark reviewed, investigate later, revoke and reopen. Retain safety restrictions.

## Step 4 — Needs Review

Decisions 1–2, 10–12, 23–24, 31–32, 37. Add the filter after Update Available, maintain lifecycle filters, show clickable issue counts and prioritize critical red, high orange, medium amber and low blue. Include incompatible installed projects and independent source rows. Count each once. Preserve sorting and reviewed history even at zero outstanding.

## Step 5 — Installation verification

Decisions 4, 11, 14, 19–22, 26–29, 33, 36–37. Put review under version badges and expose expandable evidence, date, original tag, method and matched count. Use manifests, verified history, project rules then matching staged payloads. Exclude utilities and optional extras. Show Verified, Missing, Modified, Unreadable, Check incomplete and Completeness unknown as appropriate. Offer file review, staging, guide, Track Reinstall and rescan. Preserve existing repair boundaries. Keep Wardrobe and UiKit, portable apps, plugins and runtimes independent. Allow an explicit unchanged verified reinstall after independent verification without attributing writes or inventing installation times.

## Step 6 — Source handling

Decisions 13, 15–18, 24–25, 34, 38. Distinguish no releases, unsupported download, unavailable, rate limited and previously available release missing. Count three genuine consecutive failures, excluding outages, cached replays and rate limits. Use targeted cached checks only when needed for ambiguous latest and missing tags beyond 15 entries. Require two independent successful confirmations of absence. Preserve last-known evidence offline, allow setting a version but require fresh data for confirming current. Add individual and bulk dismissal, restore from Settings, reset on recovery, changed issue or re-add. Keep review independent.

## Step 7 — Integration

Use the existing Miami theme, text and icons, English and Dutch, focus return, responsive drawer and offline loading safeguards. Preserve project aliases, source controls, manual workflows and specialized detectors.

## Step 8 — Acceptance

Run isolated Rust and frontend tests, plus a project-review group in the offline Edge harness and all 159 earlier scenarios. Exercise 960 × 620, 1280 × 820 and 1920 × 1080.

| ID | Decisions | Acceptance |
| --- | --- | --- |
| PR31-01 | 3, 5, 14 | RemoveStore's generic tag, published digest and installed DLL give Up to date and 1 of 1 matched. |
| PR31-02 | 3, 6, 9 | Numerical, prerelease, generic, equivalent, ambiguous and older selected releases agree. |
| PR31-03 | 7–8, 35 | Preserve earlier downloads and stages when a tag, filename and size are reused. |
| PR31-04 | 4, 7, 22, 27 | Confirm, revoke, accept modifications and reopen on changed files or release. |
| PR31-05 | 1–2, 10, 23 | Needs Review counts, overlapping filters, severity order and navigation. |
| PR31-06 | 11–12, 37 | Review, investigate later, reopen and preserve warnings and restrictions. |
| PR31-07 | 13, 34 | Three genuine failures, exclusions for outages, throttling and cache reads. |
| PR31-08 | 15–17, 25 | Dismiss, clear all, restart, restore, recover and re-add. |
| PR31-09 | 18, 24, 32 | No releases, no supported package, source-only actions and deduplication. |
| PR31-10 | 19, 26, 33 | Wardrobe Studio current but incomplete, guided manual repair. |
| PR31-11 | 20 | UiKit retains its own version and compatibility. |
| PR31-12 | 21 | LootGoblin Tracker app, plugins and runtime remain independent. |
| PR31-13 | 28–29 | Mixed versions, absent and unreadable files, partial checks. |
| PR31-14 | 31–32 | Incompatible installed projects still visible with accurate total. |
| PR31-15 | 36 | Unchanged reinstall requires independent verification and player choice. |
| PR31-16 | 9, 13, 38 | Pagination, targeted checks, disappearance, recovery and throttling. |
| PR31-17 | 6–7, 12 | Legacy profiles, aliases, conflicts, receipts, restart and game isolation. |
| PR31-18 | 10–11, 23, 37 | Keyboard, focus, overflow, English dark and Dutch light at three window sizes. |
| PR31-19 | 19–22, 26–29 | Compare fixture trees for read-only review, dismissal and repair guidance. |
| PR31-20 | 30 | Verify release packages, diagnostics, checksums, screenshots and guide. |

## Step 9 — Windows handoff

Run diagnostics preparation, cargo fmt --all --check, cargo clippy --workspace --all-targets --locked -- -D warnings and cargo test --workspace --locked --no-fail-fast. Run npm ci, lint, test and build in app. Run targeted project-review screenshots and Project Details, package:windows, full test-preview-network --report-all and test-preview-resources. Check exits, tested vs packaged assets, licenses, diagnostics, sidecars, changed and new files. Inspect archives without running installers. Update README and the Preview 31 guide. Under target/preview-31 provide release/gtavista.exe with notices and diagnostics, packages/GTA-VIsta_0.1.0-preview.31_x64-setup.exe and portable ZIP with SHA-256 sidecars, screenshots, logs, verification.md and independently verified SHA256SUMS.txt. Document limitations and simulated checks. Complete the Goal only after acceptance and handoff.
