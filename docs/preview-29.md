# GTA VIsta Preview 29 · Project Details

**Windows x64 · 0.1.0-preview.29**

Open a project in **Mod Library**. Use **Overview**, **Guide**, **Installation** and **Source** to move through the drawer. The expand button gives long instructions more room. Press Escape to return to the library. The screenshots below use simulated projects and versions. The sample warning is fictional.

![Overview with Installed and Latest badges, folder shortcuts and release notes](preview-29-overview.png)

## Choose a release

**Installed** refers to the selected game. A dash means VIsta found no installation. **Unknown** means it found one but could not confirm a version. **Latest** is the newest available target in the feed. **Last known** means source information may be out of date.

The drawer starts on the latest release. To choose another one, go to **Guide → Version**. The amber **Selected** badge, action row, folder shortcuts, instructions and tracking follow that choice. The library card keeps targeting the latest release. Selecting a release leaves your files untouched.

| Selected release | Shortcut | Tracking action |
| --- | --- | --- |
| First install | Install | Track Install |
| Same version | Reinstall | Track Reinstall |
| Newer | Update | Track Update |
| Older | Downgrade | Track Downgrade |
| Versions cannot be compared | Review | Track installation |

Choose **Download** or [Import ZIP](preview-24.md). If automatic staging is off, choose **Stage**. Use the small folder links below those buttons to open the matching copy. A different asset carrying the same release tag can require a separate download. **Saved releases** shows retained packages and retries.

**What’s new** opens when the target is newer. For example, if you have 1.0.5 and select 1.0.8, available notes for 1.0.8 appear first. Expand 1.0.7 and 1.0.6 individually. **Show more** expands text in the drawer. **Load older release notes** requests another page when the starting release is missing. The source can omit releases, use nonstandard tags or have incomplete notes. A notes-only entry never becomes a download choice.

[Release history example](preview-29-notes.png) · [Narrow light layout in Dutch](preview-29-narrow-nl.png)

## Prepare an installation

![Guide showing installation type, a possible shared component downgrade, and update paths](preview-29-guide.png)

1. **Check the installation type.** VIsta inspects the selected staged package for programs, scripts, loose files and folders. Expand **Package contents** to see the paths. These describe the archive layout. Check warnings about possible duplicate plugins and loader mismatches before copying anything.
2. **Correct the type if needed.** Choose **Change**, select a method and save. It applies to this asset. Select **Apply to future releases too** to set a project default. Choose **Automatic detection** with the same checkbox to clear that default. Earlier installation records and linked portable apps stay intact.
3. **Read the instructions.** Select **Install** or **Update**. The guide prefers relevant packaged instructions, followed by release notes, repository guidance and a file-based suggestion. Expand **Compare** for another source. Use the dropdown to inspect other platforms, editions or methods. VIsta highlights a recognized starting-version condition. If the version is uncertain, review all applicable paths.
4. **Check dependencies.** Expand the summary to compare the installed component and the supplier in the selected package. A component may be optional, included, installer managed or still need verification. For example, a supported Wardrobe Studio package can supply UiKit. UiKit has its own version. Editing the Wardrobe Studio version cannot establish it. A shared-component downgrade warning names other known users.

[Installer-managed UiKit example](preview-29-dependencies.png)

### Where the instructions come from

VIsta reads supported plain-text and Markdown documentation from intact staged packages. It uses bounded excerpts and skips common developer and runtime folders. After a transfer, incomplete local directions can trigger a background README check. **Get instructions** or **Check README** uses the shared 24-hour cache and provider cooldowns. Staging a saved file and importing a ZIP remain available offline. Repository text can describe a different release. Follow the source link to check missing or contradictory steps.

An explicit withdrawal or advice against running an installer appears above the guide. Read the original warning before deciding how to proceed. Tracking requires acknowledgement for the affected selection. Changing the installer resets the acknowledgement. An acknowledgement only confirms that you saw the warning. VIsta cannot certify the safety of an installer or catch every author warning. An ordinary antivirus disclaimer alone does not require acknowledgement.

[Example warning and acknowledgement](preview-29-warning.png)

## Track and review

The third release button opens the guide. **Track** opens a separate form. Choose the installer when more than one is plausible, verify the game and expected version, and start tracking **before** you run anything. Run the installer or copy files yourself. Avoid other installations during this session.

The drawer and tracking banner show progress. **Finish & Review** rescans your game. Check changed files, dependency evidence and duplicate-loader warnings. Save only the files and links you recognize. **Cancel** discards tracking after confirmation. It cannot undo changes made by an external installer.

**Current Installation** shows the recorded method and available date, counted files, conflicts and installation history. **Tracking ended** is the end of an observation. **Edit project** or the installed-version control appears when evidence allows corrections. Choosing an older target leaves this section tied to the active game.

[Tracking in the drawer](preview-29-tracking.png) · [Current Installation and files](preview-29-installation.png)

## Portable applications

For a portable companion, use the app controls to check the linked copy, launch it, open its folder, set an update method or enable **Start alongside game**. Check the game’s plugins separately. **Track plugin installation** records game changes. Updating the companion alone cannot establish plugin or runtime versions. See the [portable app workflow](preview-23.md) for separate-copy updates, data review and rollback.

[Portable plugin example](preview-29-portable-plugins.png)

## Try the local preview

Close any other VIsta window first. Extract the whole portable ZIP to a separate folder and run **gtavista.exe** there, or use the executable with the adjacent licenses and diagnostics in the Preview 29 release folder. The installer is unsigned. The portable application uses the normal VIsta profile unless you set `GTAVISTA_HOME` to a separate test folder. A separate extraction folder alone does not isolate your profile.
