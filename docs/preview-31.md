# Project review in GTA VIsta Preview 31

Windows x64 · 0.1.0-preview.31 · [Design](project-review-design.md) · [Acceptance plan](preview-31-plan.md)

Extract the complete portable ZIP and run **gtavista.exe**, or use the unsigned setup program. Both builds use your existing VIsta profile. The screenshots below use isolated example data.

## Find what needs attention

Open **Mod Library → Needs Review**. Projects appear once, even with several issues, and can also appear under Installed. The default order puts safety and build problems first, then missing requirements or duplicate plugins, uncertain versions, and source issues. Installed projects with incompatible builds appear here even if hidden elsewhere. Choose another sort when helpful. Key conflicts stay in [Key Bindings](https://github.com/DeadshotOMEGA/GTA-VIsta/blob/49d26447e87db59f2539a428a1202c423e60d4eb/docs/preview-30.md).

![Review queue with project and source totals](preview-31-library.png)

Select a card’s issue count to open the findings. **Investigate later** leaves an issue open. **Mark reviewed** takes it out of the count until the evidence changes. Expand **Reviewed issues** to reopen it. Existing loader conflict decisions remain in the installation file list. Acknowledging a warning leaves the underlying restrictions in place.

## Check the installed release

Expand **Version evidence**. A matching primary DLL can identify RemoveStore even if the author calls every version *release*. For ZIPs, VIsta compares extracted payloads with installed files. Downloading or staging alone leaves installation unconfirmed. Numbered releases use version order including prereleases. Ambiguous labels use the provider’s latest designation when available, then publication dates. Choosing an older release in the guide leaves the card on the latest release.

![RemoveStore exact file match](preview-31-removestore.png)

Use **Review installation** to identify a release, enter a version or confirm the current release. A confirmation records your judgment for this game and these files. You can revoke it and inspect the earlier decisions. Offline, use **Set installed version** and check the last known information. Refresh the source before confirming the latest release.

If files differ, review the differences before accepting an intentional modification. A changed file or replacement can reopen review. **Replacement available** means the same tag now points to different content. Check the previous copy before downloading and staging the new one separately. A change to metadata alone can require comparison. Mixed versions need inspection before an upgrade recommendation.

## Repair a manual installation

**Up to date** identifies a release. A companion can still be missing. Check the paths and individual results before deciding to reinstall. **Completeness unknown** means VIsta lacks a dependable required file list. **Check incomplete** means inspection could not finish. Resolve access problems and rescan before changing files.

![Wardrobe Studio with a missing companion](preview-31-installation.png)

1. Inspect the matching staged copy and open the installation guide. Check the selected version and requirements. A newer compatible UiKit keeps its own version. Portable applications and game plugins also have separate checks.
2. Select **Track Reinstall** when available. Run the author’s installer or copy the files yourself. **Repair project link** only reconnects an existing file. Use Mod Files for existing VIsta-managed repairs.
3. Finish tracking and review the results. If the expected files independently verify and nothing changed, **Record verified reinstall** can record your report and the tracking end time. An empty change list alone cannot prove a reinstall.
4. Rescan files and check the outstanding issues again.

## Clear a notification

Choose **×** beside Try again or **Clear all** for several notices. Restore an entry under **Settings → Mod sources → Dismissed notifications**. Dismissal leaves retries and review counts alone. A changed problem, recovery followed by another failure, or removing and adding the source again resets the dismissal.

Repositories with no releases or no supported package can still be linked to installed files. Three genuine consecutive failures qualify for review. Cached reads, outages and throttling do not count. Two successful checks confirming disappearance trigger a missing release warning. VIsta can check an older tag separately if the first 15 releases omit it. Review the repository before using any earlier local copies.
