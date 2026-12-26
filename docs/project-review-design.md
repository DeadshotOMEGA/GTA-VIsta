# Project review and release identification · Preview 31

[Issue #3 · Mods with issues](https://github.com/DeadshotOMEGA/GTA-VIsta/issues/3) · [Glossary](../GLOSSARY.md) · [Project Details](https://github.com/DeadshotOMEGA/GTA-VIsta/blob/49d26447e87db59f2539a428a1202c423e60d4eb/docs/project-details-design.md)

**Approved design · 38 decisions across five rounds.** See the [Preview 31 guide](preview-31.md).

## Why RemoveStore needs a different result

[RemoveStore](https://github.com/Parkeriscoo/RemoveStore/releases/tag/release) publishes a DLL under the tag `release`. At review time the installed DLL, VIsta's package receipt, the verified installation record and [GitHub's published file](https://api.github.com/repos/Parkeriscoo/RemoveStore/releases/latest) all agreed on the file's SHA-256. This copy should qualify as **Up to date**.

Preview 30's [version comparison](../app/src/releases.ts) cannot order that tag. The [release picker](../app/src/screens/ModPage.tsx) accepts identical tag text, while the card says **Compare versions** and the [installation action](../app/src/library.ts) calls for review. An author can also replace a download without renaming its tag. A match between two files can settle whether they are the same even when their labels give no chronological order.

## Round 1 · Approved decisions

### 1. Add Needs Review to the Mod Library

Place an amber **Needs Review** filter after **Update Available**. Count each affected project and independent source once under decision 32. Keep existing filters available so a project can appear in **Installed** and **Needs Review** at the same time.

### 2. Include issues that warrant attention

| Include when supported by evidence | Leave out on its own |
| --- | --- |
| Unknown installed version, incomparable releases or an installed version ahead of the published release | Ordinary update available |
| Changed release file under an existing tag | Intentionally pinned version |
| Missing required dependency or incompatible game build | Missing optional dependency |
| Unresolved duplicate plugin or an author safety warning | Key binding conflicts, which stay in Key Bindings |
| Confirmed missing required file or conflicting project versions | Unknown installation completeness alone |
| Repeated source refresh failure or confirmed disappearance of a previously available release | A repository that has never published a release |

### 3. Resolve exact matches automatically

Use direct file evidence first. An installed file that identifies the project release and matches its published checksum, or a verified installation tied to the latest package, establishes **Up to date**. A shared dependency alone cannot identify the release. Recognized equivalent numerical versions also qualify when no stronger evidence contradicts them. A download or staged package alone establishes no installation.

Without stronger evidence, identical nonnumerical tags, incomparable versions and unknown installed versions require review. For an archive, compare installed files with the corresponding extracted files. The checksum of the ZIP describes the archive itself.

### 4. Let players review an installation

Offer **Review installation** in Project Details with **Confirm up to date**, **Set installed version**, **Identify installed release** and **Investigate later**. Players can change or revoke a confirmation. Keep the player's judgment distinguishable from automatic verification and from a manually recorded version.

### 5. Make generic tags readable

Show a recognizable tag and the publication date when available, for example **Release · Dec 21, 2026**, **Stable · Dec 21, 2026** or **Nightly · Dec 21, 2026**. Keep numbered labels concise, such as **1.4.2** for `v1.4.2`. Preserve the exact source tag and expose it in Project Details.

### 6. Use consistent release identification

Apply the same interpretation across Mod Library, Project Details, Installations, Frameworks, portable applications and installation tracking. Keep each provider's specialized detection. Preserve the distinction between a player's installed copy, the latest release and the release selected for inspection.

## Round 2 · Approved decisions

### 7. Remember confirmations for the specific installation

Associate each confirmation with the selected game, project, installed files and published release. Preserve it through restarts, rescans, renames and artwork changes. Re-evaluate the evidence when installed files change.

### 8. Detect replacement releases

Compare the downloadable content using its hash, asset identifier, upload date and size when available. Retain the source's original release tag.

| Evidence | Result |
| --- | --- |
| Same tag and identical content | Preserve **Up to date**. |
| Same tag with a confirmed change in content | Show **Replacement available** in **Update Available** and flag the change for **Needs Review** under decision 2. Preserve prior packages under decision 35. |
| Same tag with uncertain indications of changed content | Request review. |
| A newer numbered version | Show **Update available**. |
| Only the description changed | Preserve the existing confirmation. |
| Installed mod files changed | Re-evaluate the installation. |

### 9. Select the latest release consistently

Keep numerical comparison and existing prerelease support when ordering is reliable. For ambiguous tags, prefer the repository's designated latest eligible release, followed by publication dates. Alphabetical order cannot establish that a download is newer.

### 10. Show the number of issues on each project card

Display a compact amber issue count alongside the release status. A player can see **Up to date** and **2 issues** together. Clicking the count opens the project drawer at the review section. A project contributes only once to the library filter count.

### 11. Show Needs Review in Project Details

When relevant, place **Needs Review** immediately below the version badges and above the release buttons. Explain each finding, its impact and the next action. Provide direct access to installation review, the affected framework, conflict review, release comparison, source retry or the author's warning as appropriate.

### 12. Keep issue decisions reversible

Use **Mark reviewed** to remember an accepted issue until the relevant evidence changes. **Investigate later** leaves it outstanding. **Reopen** restores a previously reviewed issue. Missing required dependencies, incompatible builds and explicit author safety warnings retain their warnings and restrictions even after acknowledgement.

### 13. Count repeated source failures

Three consecutive genuine failures qualify a source for review. A successful check resets the count. Exclude known rate limits, provider cooldowns and general internet outages. Preserve the existing [source retry behavior](https://github.com/DeadshotOMEGA/GTA-VIsta/blob/49d26447e87db59f2539a428a1202c423e60d4eb/docs/source-refresh.md).

### 14. Explain the version evidence

Add an expandable **Version evidence** area in Project Details. Include installed and latest releases, verification method, matched file count, source, original tag and last check time. Label a player decision **Confirmed by you**, include the date and offer revocation.

For RemoveStore, show **Exact file match** and **1 of 1 matched** when the installed DLL matches the published file. A manual confirmation is unnecessary in this case.

## Round 3 · Approved decisions

### 15. Clear source notifications from Mod Library

Place a small **×** labelled **Dismiss notification** next to **Try again** for each source in the [library banner](../app/src/screens/Discover.tsx). Offer **Clear all** when multiple notifications are visible. Hide the entire banner when the last one is dismissed.

The reported example is **No downloadable release found** for `Observe-1/gta6-custom-outfit-names`. Dismissal must work even when the source has no project card.

### 16. Remember a dismissal while the same problem continues

Keep the notification hidden across restarts and repeated checks that report the same problem. A changed check time alone has no effect. Show a notification again if the problem changes, the source recovers and later fails again, or the player removes and re-adds the source. Continue automatic checks and normal retries.

### 17. Distinguish dismissal, review and resolution

| Action | Effect |
| --- | --- |
| **Dismiss** | Hide the banner entry. Keep the issue visible in [Settings → Mod sources](../app/src/screens/Settings.tsx) and in **Needs Review** when it qualifies. |
| **Mark reviewed** | Remove the accepted issue from outstanding review counts while the relevant evidence remains unchanged. Preserve the warnings and restrictions in decision 12. |
| **Resolve** | Correct the underlying condition. A successful check can establish that the problem has cleared. |

### 18. Explain why a source has no download

| Message | Meaning |
| --- | --- |
| **No releases published** | VIsta reached the repository and found no published releases. |
| **No supported download** | Releases exist, but none offers a package VIsta can use. |
| **Repository unavailable** | VIsta could not access the repository. |
| **Rate limited** | The provider has temporarily restricted requests. |

Offer **Open repository** where appropriate. Players can still link a manually installed project to a repository without a downloadable release.

### 19. Check installation completeness separately from the version

A verified primary file can identify the installed release even when a required companion file is missing. Count only files known to be required for this installation. Exclude optional extras and files for other installation choices.

For example, Wardrobe Studio 1.0.8 with a missing required DLL can show **Up to date**, **Incomplete** and **3 of 4 files verified** together. Offer **Review installation** and guide the player toward repair or reinstallation of that release. A missing file alone does not mean a newer release exists.

### 20. Verify dependencies independently

Confirming Wardrobe Studio 1.0.8 leaves UiKit's own installed version, such as 1.1.2, unchanged. Check the installed dependency against its actual requirements. Recognize a newer compatible copy and avoid recommending a downgrade to the bundled version.

### 21. Check portable applications and game components separately

Keep the application's version evidence independent of the plugins and runtime installed for each game. For example, LootGoblin Tracker can be current while `auto_tracker.luau` matches the bundle, `auto_tracker.asi` differs and ScriptHookVI needs review. Confirming any one component leaves the others unchanged.

### 22. Reopen a confirmation when file evidence contradicts it

When a definitive file difference contradicts a player's earlier confirmation, reopen the issue, explain what changed and preserve the original confirmation in project history. Offer **Review differences**, **Confirm modified installation**, **Download latest release** when available and **Investigate later**. Keep genuine updates and replacement releases visible even when the player has accepted a local modification.

## Round 4 · Approved decisions

### 23. Prioritize the most serious outstanding issue

Default **Needs Review** to severity order. Show each project once, ranked by its most serious outstanding issue. Keep the existing library sorting choices available. Pair the severity colour with a text label.

| Priority | Examples | Colour |
| --- | --- | --- |
| Critical | Author safety warning, incompatible game build | Red |
| High | Missing required files or dependencies, duplicate plugins | Orange |
| Medium | Unknown installed version, conflicting release evidence | Amber |
| Low | Repository and source problems | Blue |

### 24. Include sources that have no project card

Show a compact source entry under **Needs Review** when a source needs attention and has no project card. Offer **Open repository**, **Try again** and **Link installed files** where applicable. For a repository that has never published a release, show a dismissible informational notification. A successful check that finds no releases does not count as a failure. Apply decision 38 if a previously available release disappears.

### 25. Restore dismissed notifications

Add a collapsible **Dismissed notifications** section under **Settings → Mod sources**. Show when each notification was dismissed and let the player restore it individually. Combine repeated reports of the same ongoing problem into one entry. Remove the entry automatically when the source recovers. Restoring a notification changes only its visibility.

### 26. Guide repairs for manually installed projects

Show the required files, their individual results and a summary such as **Installation incomplete · 3 of 4 files verified**. For Wardrobe Studio, identify which companion DLL is missing so the player can inspect it before reinstalling.

Offer **Open staging folder**, **Open installation guide**, **Track Reinstall** and **Rescan files** as applicable. The player runs the installer or copies the files. Preserve the existing [Mod Files repair action](../app/src/screens/MyMods.tsx) for VIsta-managed files. [Repair project link](../app/src/components/Recovery.tsx) fixes a link to an existing file and leaves the file itself untouched.

### 27. Remember intentional modifications

Let the player choose **Confirm modified installation** and display **Modified · Confirmed by you**. Tie the decision to the game, project, exact local files and reference release. Keep the observed differences visible. Reopen review when those files change again or the author publishes a replacement.

### 28. Handle mixed versions consistently

The [Mod Library matching logic](../app/src/manage.ts) can select a single file where [Installations](../app/tests/manageProjects.test.mjs) recognizes competing version claims. When files for the same project indicate conflicting releases and no single release can be established, show **Mixed versions** across VIsta. List the conflicting files and their versions in Project Details. Hold update recommendations until the conflict is understood.

Independently versioned components such as UiKit retain their own version checks under decisions 20 and 21.

### 29. Distinguish missing files from an incomplete check

| Result | Evidence |
| --- | --- |
| **Missing** | VIsta successfully checked the relevant location and established that a required file is absent. |
| **Modified** | VIsta read the file and established that its contents differ from the expected copy. |
| **Unreadable** | VIsta located the file but could not inspect it. |
| **Check incomplete** | VIsta could not finish checking the relevant files or folders. |

An unsuccessful scan alone cannot invalidate a confirmation or justify recommending a reinstall. Apply decision 22 only when there is definitive evidence of a difference.

### 30. Give project review a dedicated preview

**Preview 31** covers issue #3, release identification, project review, installation completeness, guided repairs and source notifications. **Preview 32** takes the remaining [Key Bindings work](key-bindings-design.md), including wider keyboard support, broader repository discovery, portable application settings and pre-install conflict warnings.

## Round 5 · Approved decisions

### 31. Keep incompatible installations visible for review

Include installed projects with an outstanding game compatibility issue in **Needs Review** even when **Show unavailable** is off. Apply the same rule to the filter count and the results. Leave the player's setting and the other library views unchanged.

### 32. Count each project or independent source once

Show the total in the **Needs Review** filter and a breakdown in the filtered view. For example, **4 projects · 2 sources** gives a total of **6**. A project with three issues contributes one to the filter and shows three on its card. If a project already shows a source problem, omit the separate entry and count for that source.

### 33. Determine which files the installation requires

Use evidence for the installed release and the player's chosen installation option, in descending order of confidence.

1. Recognized installer records and installation manifests.
2. Previously verified installation records.
3. Known installation rules for the project.
4. Relevant files in a staged copy of the matching release.

Exclude documentation, optional components, alternatives for other loaders and installer utilities. A staged file can help identify what to look for. Its presence in staging cannot prove it was installed.

Show **Completeness unknown** when the required file set cannot be established reliably. Avoid a missing-file verdict, invented file count or repair recommendation on that basis. Use **Check incomplete** under decision 29 when VIsta knows what to inspect but cannot finish inspecting it.

### 34. Preserve version evidence while offline

Keep existing confirmations and label cached release information **Last known**. Where applicable, show **Up to date · Last checked yesterday** using the last successful check. A failed refresh cannot advance that time. Allow **Set installed version** offline. Require current release information for a new **Confirm up to date** decision.

### 35. Preserve downloads and staged copies when an author reuses a tag

If the author replaces the RemoveStore DLL under the tag `release`, label downloaded and staged copies of the superseded file **Previous release**. Keep both intact. Offer a separate download and staging operation for the replacement. The shared tag alone cannot satisfy either step for the new file.

When the evidence only suggests a replacement, follow decision 8 and request review before identifying either copy as superseded.

### 36. Record a verified reinstall even when the files are unchanged

After tracking ends, allow the player to record a **Verified reinstall** if VIsta independently verifies the expected files for the selected release. Keep the player's report of running the installer separate from the observed file changes. If the contents were identical, the record can say **Reinstall reported by you · Files verified · No changes detected**.

An empty change list alone cannot verify a reinstall. Retain the actual tracking end time and avoid inventing file writes or an installation time.

### 37. Make reviewed issues easy to find and reopen

Add a collapsible **Reviewed issues** section to **Needs Review** and to each affected Project Details drawer. Show the original issue, review date, decision and **Reopen** action. Keep reviewed issues out of outstanding counts. Players can still reach the section when the outstanding count is zero.

Reopening an issue restores it to the outstanding list. Acknowledged safety and compatibility restrictions continue to apply under decision 12. Dismissed source notifications remain separately accessible under decision 25.

### 38. Flag a previously available release that disappears

Preserve the last known release information, local downloads, staged copies and installation records. Avoid automatically recommending the cached download. When repeated successful source checks confirm the disappearance, show **Previously available release missing** and request review.

| What VIsta knows | How to handle it |
| --- | --- |
| The repository has never published a release. | Show the dismissible information from decision 24. |
| The provider cannot be reached or has limited requests. | Keep the last known information. Apply decisions 13 and 34. A failed check cannot establish disappearance. |
| The author has replaced the file under the same tag. | Apply decisions 8 and 35 to the replacement and the preserved copies. |
| Successful checks repeatedly confirm a previously available release is gone. | Request review. Disappearance alone does not establish why the release was removed. |
| The author explicitly warns against the release. | Preserve the safety warning and restrictions under decision 12. |
