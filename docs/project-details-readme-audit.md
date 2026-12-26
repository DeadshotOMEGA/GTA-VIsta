# Project Details · Repository Instructions audit

**22 December 2026 · Research for [Project Details](project-details-design.md)**

The most useful change is to read each document all the way through and separate installation, update and removal text. Adding heading synonyms alone would still miss version-specific directions in bold labels, ordinary sentences and expandable HTML sections.

## Scope and baseline

The active game's 26 distinct project links matched the 26 distinct projects in its saved installation history. The review covered all 25 primary GitHub READMEs and the primary GTA Hub README for Homestead. These are the public default-branch documents at review time. They can differ from the releases a player has installed. No game rescan was needed.

For comparison, the review also covered four other enabled sources and Homestead's separate installer. The configured GitHub fallback for Homestead returned HTTP 404 for both the README and repository contents. The primary GTA Hub README was available. The mirror and installer are separate from the 26-project count.

An isolated harness passed each README as text to the [unchanged Preview 28 extractor](../crates/core/src/framework_online/install_notes.rs#L149-L233). The following counts apply only to the 26 linked projects.

| Observation | Count | Interpretation |
| --- | ---: | --- |
| READMEs containing player installation steps | 23 | Show Me the Logos points to releases. Fishing Reimagined and RemoveStore have no current player installation steps. |
| Preview 28 returned an excerpt | 23 | 22 contained steps. One was the Show Me the Logos referral. The extractor missed DriveHUD’s instructions. |
| Separate Markdown update headings | 5 | Wardrobe Studio, Brian’s Boatworks, Rich Presence, DriveHUD and Homestead. None of those five update sections appeared in the extracted text. |
| Additional projects with update steps or advice inside install text or HTML | 9 | ExtendedShops, SumoNoir, Gloves, Too Much Baggage, TAMED, VanIty, Real Car Logos, ViceNativeELS and x3GPS. |
| Additional project with a settings migration note | 1 | Extended Trunk Outfits describes preserving an older configuration. |

The [heading exclusions](../crates/core/src/framework_online/install_notes.rs#L22-L41) reject titles starting with `update`. The [section loop](../crates/core/src/framework_online/install_notes.rs#L187-L202) also stops after the first matching section. Both behaviors matter. Homestead's excerpt mentions updating an older app, yet misses the dedicated update section. A simple keyword count would miss that distinction.

## All 26 linked projects

The links point to the relevant public source lines where available. The cues below are examples for tests. They should apply across projects without hardcoding repository names.

| Project and README | Heading or cue | What to preserve or avoid |
| --- | --- | --- |
| [Wardrobe Studio](https://github.com/SirReborn/wardrobe-studio/blob/main/README.md#L111-L147) | `install` anchor and image, nested `Update` | Read the anchor even without a Markdown title. Keep the update and the following removal instructions separate. |
| [VanIty](https://github.com/properrrr/VanIty/blob/main/README.md#L31-L38) | `Installation` + `When updating` | Keep the settings-preservation note with the update. |
| [Brian’s Boatworks & Marina](https://github.com/sjackp/brians-boatworks-marina/blob/main/README.md#L10-L24) | `Install` + `Updating from an older version?` | Preserve the branches for different starting versions and the backup warning. |
| [Glove Compartment](https://github.com/sjackp/glove-compartment/blob/main/README.md#L13-L30) | `Install` + bold `Updating from …?` | The 2.0 and 1.2.5-or-older paths differ. Preserve both conditions. |
| [Too Much Baggage](https://github.com/sjackp/Too-Much-Baggage/blob/main/README.md#L13-L30) | `Install` + bold `Updating from …?` | The older cutoff here is 1.9.7. Avoid reusing the cutoff from Gloves. |
| [ExtendedShops](https://github.com/iMex6K/ExtendedShops/blob/main/README.md#L48-L84) | `install` anchor, image and `Install by hand, update, uninstall` summary | Read past the intervening scanner note. Keep save warnings and divide the summary by its bold labels. Setup and ZIP users have different steps. |
| [Real Car Logos](https://github.com/robin00795/gta6-real-car-logos/blob/main/README.md#L31-L48) | `Install` + `To update from an older version` | The update refers back to the install steps. Preserve that reference. Keep `Desinstaller.bat` out of the install path. |
| [SumoNoir Achievements](https://github.com/Sumo1433/SumoNoir-Achievements/blob/main/README.md#L172-L194) | `Installation` + `Updating and removing` summary | Split the two paragraphs inside the collapsible block. Retain the surrounding compatibility notes. |
| [TAMED](https://github.com/eyedeuh/TAMED/blob/main/README.md#L85-L121) | `INSTALLATION`, `Vodka`, `LARP`, decorated `Update` label | Keep the shared backup warning visible. Separate the two layouts and the adjacent uninstall line. |
| [Show Me the Logos](https://github.com/rubidadium/show-me-the-logos/blob/main/README.md#L9-L18) | `Installing` | The section directs players to the release. Look there for actual steps and label the referral. |
| [ViceNativeELS](https://github.com/paulohenriquekavasouza/vicenativeels/blob/main/README.md#L20-L33) | `Install` + `To update` | Preserve the verification hint and the separate ASI replacement guidance for this release. |
| [Real Garages VI](https://github.com/korpsicle/real-garages-vi/blob/main/README.md#L78-L105) | `Requirements` + `Install` | Nested instructions for phone-kit belong to a prerequisite. Separate optional components and the source-checkout alternative. |
| [GTA VI Rich Presence](https://github.com/michaelpopi1/GTA-VI-Rich-Presence/blob/main/README.md#L112-L171) | `Quick Install`, `Windows`, `Manual Installation (optional)`, `How to Update` | Honor operating-system branches, including inline platform labels. Ignore fake headings inside code fences. |
| [Evail’s DriveHUD](https://github.com/evaildev/vodka-evail/blob/main/README.md#L87-L128) | `Before you start`, `Download (no building)`, `By hand`, `Updating` | The download section contains the player instructions. Distinguish an older mod migration from a runner update. Preview 28 returned no excerpt. |
| [Persistent Cars](https://github.com/affifuddin-hazam/persistent-cars/blob/main/README.md#L34-L46) | `Requirements` + `Install` | Preserve the ASI and its companion folder together. A future feature mentioned under known issues is unrelated to upgrading. |
| [phone-kit](https://github.com/dazacode/phone-kit/blob/main/README.md#L40-L59) | `Requirements` + `Install` | Distinguish the main package, example app and optional menu. Stop before the developer tutorial. |
| [Fishing Reimagined](https://github.com/Likesmod/Fishing-Reimagined/blob/main/README.md#L9-L16) | `Release status` | The author reports unresolved installer detections and advises against running it. Surface this separately from any older packaged instructions. No current player install guide. |
| [x3GPS](https://github.com/Alexr03/x3GPS/blob/main/README.md#L67-L81) | `Install` + `To update` | Retain runner-version conditions. Split removal from the update even when both are in the same paragraph. |
| [VarIable Weather Everywhere](https://github.com/Adstar123/VarIable-Weather-Everywhere/blob/main/README.md#L56-L114) | `Install` + `Under VODKA`, `Under larp-more-better`, `Under PengVIn` | The opening steps assume larp. Preserve the author’s caveats and the distinct runner settings. |
| [VISE](https://github.com/letilav0/VISE/blob/main/README.md#L41-L97) | `Install (30 Seconds)` + `Windows` | Keep the relevant runner table row and loader warning. Exclude Installing Mods, SDK setup and developer diagnostics. The original excerpt hit its length cap. |
| [Status HUD](https://github.com/nilszh/status-hud/blob/main/README.md#L35-L55) | `Requirements` + `Installation` | Retain the backup warning, script files, verification step and incompatibility note. |
| [Make Way](https://github.com/nilszh/make-way/blob/main/README.md#L43-L57) | `Requirements` + `Installation` | Keep the copy alternative and log check together. ZIP contents elsewhere are supporting evidence. |
| [Extended Trunk Outfits](https://github.com/Vausito/extended-trunk-outfits/blob/main/README.md#L37-L65) | `Install`, `Easy way`, `By hand` | Keep separate installer and manual alternatives. Settings contains a version-specific preservation note. |
| [RemoveStore](https://github.com/Parkeriscoo/RemoveStore/blob/main/README.md#L1-L4) | No installation heading | The README describes scope and compatibility only. Fall back to other sources and report unavailable instructions honestly. |
| [VolumeTiers](https://github.com/realdegrees/VolumeTiers/blob/main/README.md#L18-L28) | `Install` with inline `Needs` | Separate the prerequisite and removal sentence from the install steps. Stop before Build. |
| [Homestead](https://git.gtahub.st/seven/homestead/) | `Install`, `Windows`, `Updates and removal` | Distinguish the standalone installer, migration from the previous app and manual ZIP. Separate application updates, mod updates and removal. |

## Comparison cases

The first four are additional enabled sources. The final entry is the linked installer for Homestead.

| Project and README | Heading or cue | What to preserve or avoid |
| --- | --- | --- |
| [HUD Meters](https://github.com/bwcon/vice-hud-meters/blob/main/README.md#L17-L126) | `Install in 1 minute` + `Install with VISE` | Separate mutually exclusive loaders even when another section sits between the two guides. |
| [LootGoblin Tracker](https://github.com/Matotoru/LootGoblinTracker/blob/main/README.md#L7-L116) | `First launch with Lite`, `First launch with Full`, `Updates and troubleshooting` | Use the selected edition. Preview 28 returned only Lite. Separate app updates from diagnostics and uninstall. |
| [Vice City FPV](https://github.com/bwcon/vice-city-fpv/blob/main/README.md#L116-L144) | `What you need` + `Install` | Preserve the table pairing shader files with their folders. |
| [Mission & Moments Replay](https://github.com/bwcon/vice-mission-replay/blob/main/README.md#L55-L109) | `Install` + `To update the mod later` | Keep the required post-copy action and its update reminder. Do not treat the optional script example as an action. |
| [Homestead Installer](https://git.gtahub.st/seven/homestead-installer/) | Introductory text, no install heading | Find player steps before the first heading. Keep app-specific backup information separate from Windows build instructions. |

## Recommended recognition rules

1. **Read the document structure first.** Recognize Markdown headings, underlined headings, HTML headings and anchors, image titles paired with anchors, and nested `details` and `summary` blocks. Accept standalone labels and bold prefixes with trailing steps. Normalize case, punctuation, icons and numbering for matching. Preserve author wording and hierarchy for display. Skip code fences, badges, navigation and tables of contents when finding headings.
2. **Identify the task.** Match Install, Installation, Installing, Quick Install, Setup, First launch and qualified forms. Treat Download as a candidate only when nearby text gives actual player instructions. Recognize Easy way, By hand and Manual installation as method choices. Treat What you need, You need, Needs, Before you start, Requirements and Prerequisites as context. Author text alone cannot establish a dependency's installed state.
3. **Find the update instructions independently.** Look for Update, Updating, How to Update, Updates and removal, Updating and removing, and update headings with a starting version. Recognize sentence cues such as When updating, To update, Coming from and On update. Keep headings, qualifiers and backup warnings attached to their steps. Read the whole guide even when the first install section has ended. Use Upgrade and Migration as additional candidate terms from the design discussion.
4. **Respect scope.** Keep system, runner, edition, loader, file type and starting-version branches separate. Show applicable guidance first when the evidence is clear. Keep alternatives accessible. Surface common warnings above the branches. Avoid matching game updates, an installer updating itself, release announcements, controls, feature roadmaps or SDK builds as mod update steps.
5. **Separate removal carefully.** Split standalone uninstall or removal steps at paragraph, list-item or sentence boundaries. Keep cleanup explicitly required for a specific migration under its original version condition. If the relationship is ambiguous, show the original passage for review. Never turn README text into executable actions.
6. **Identify gaps and conflicts.** Label referrals, unavailable directions and clipped text. Preserve significant author warnings even when a staged document is preferred. Keep relevant links to the source document available. Show conflicting advice and identify the package or project each excerpt came from.

## Staged documentation spot checks

These observations come from selected local packages and are separate from the repository counts.

- **Real Car Logos** includes `LISEZMOI.txt` with French and English sections. Recognize plain text blocks such as `INSTALLER`, `METTRE A JOUR`, `INSTALL` and `UPDATE`. Keep one language together and exclude the removal blocks.
- **Wardrobe Studio** includes `README.txt` and `README-players.md`. A standalone Install title and a Steps section under a setup title are both useful. Prefer the documentation matching the selected package when its filename or version differs from the current repository.
- **Homestead** uses Install and play, Update on Windows and Windows without the app in an older package. Its current project README uses different headings.
- **VISE** includes a runner integration document. A README filename alone gives no assurance that it contains a player's setup guide.
- **Fishing Reimagined** includes older INSTALL directions in a staged text file. The [current author warning](https://github.com/Likesmod/Fishing-Reimagined#release-status) should remain prominent even if an older package has a complete guide. This audit did not assess any installed binary.

## Suggested acceptance checks

Use short synthetic fixtures reflecting the patterns above. Exercise the checks offline in both drawer widths.

- A separate update section survives a preceding install section, including a nested heading and a mixed update/removal section.
- A version-specific update keeps its conditions and warnings. An unknown installed version leaves all paths visible.
- An image-based heading, HTML summary outside the first section, inline bold update cue and bilingual text file each produce the correct excerpts.
- Windows and the selected runner, package type or edition receive the relevant instructions. Ambiguity leaves the choice with the player.
- A missing guide, release referral, clipped excerpt, unresolved author warning and conflicting staged advice each have a distinct visible result.
- Developer build steps, code comments, uninstall-only content and game update references cannot become recommended installation steps.
