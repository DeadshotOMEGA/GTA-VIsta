# GTA VIsta Preview 24 · Import a ZIP

If a download fails or you already have the author's ZIP, you can save it in VIsta Downloads and stage it offline. The project and matching release need to be known to VIsta.

## Import a mod

1. Open **Mod Library** and select the mod. Pick the version you downloaded in the project drawer. The card keeps targeting the latest version.
2. Choose **Import ZIP** below the three action buttons. The expected file name appears next to it. A failed download also offers this option.
3. Select the release ZIP in Windows. Choose **Move** to transfer it to the Downloads folder configured in **Settings → Storage**. Choose **Copy** to keep the browser download as well. **Cancel** leaves both locations alone.
4. With **Automatically stage after downloading** enabled, VIsta starts staging immediately. Otherwise use **Stage** when ready. The usual large-file approval and archive checks apply. No installer runs during import.

![Import ZIP for the selected release in Mod Library](preview-24-import.png)

Use the author's release asset. GitHub's generated source-code ZIP usually contains a different set of files. VIsta accepts the original filename and common browser duplicates such as `ExtendedShops (1).zip`. It saves the file under the release name in a managed subfolder. The same verified download can be reused.

## Import a framework

In **Frameworks**, choose **Import ZIP** on a supported card. VIsta uses the cached release, checks the runner variant and requires the publisher’s SHA-256. A developer SDK or a package for a different runner will fail the check. If release details are missing, use **Check for updates** once the host is reachable.

[See the Frameworks example](preview-24-framework.png)

## If the import fails

- Check the selected release and file name. VIsta checks the ZIP directory and compares the file size and SHA-256 when the publisher supplies them. Without a publisher hash, these checks cannot prove who created the file.
- VIsta keeps the original if saving or verification fails. A move from a protected folder, a changed file or a failed staging attempt can leave the original in place. VIsta tells you when it saved a copy instead.
- A large-file prompt controls extraction. Choosing **Keep download** leaves the saved ZIP in VIsta Downloads. Use **Stage** to try again.
- If the correct ZIP is already saved, use **Open download folder** or **Stage**. If only its staged files remain, **Import ZIP** can restore the matching archive.

The screenshots show simulated projects. Preview 24 is an unsigned Windows x64 build for local testing. Close previous VIsta windows before starting it. Installed and portable copies normally use the same profile.
