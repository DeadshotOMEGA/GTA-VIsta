# Installation and storage in Preview 32

Windows x64, 0.1.1-preview.32. Screenshots use sample data.

## Before installing

Open the staged project's **Install & Update Guide**. Expand a key warning to compare the new action with active bindings from other projects. You can continue, investigate the overlap in Key Bindings or cancel. A partial scan can miss shortcuts. Staged actions stay out of the installed list.

![A staged F6 shortcut overlaps an installed shortcut](preview-32-guide.png)

## Track an installation or update

Start tracking before copying files or running an installer. Wait while VIsta checks your selection and takes the first snapshot.

![Snapshot preparation](preview-32-preparing.png)

When **Ready to install** appears, VIsta opens the staged folder. A package laid out under mods, plugins or scripts opens alongside the runner root. Loose files with a known destination open alongside the relevant loader folder. Choose a destination when the layout is ambiguous. An installer opens only its staging folder. VIsta never runs it for you.

![Ready notice for a batch installer](preview-32-ready.png)

If Explorer cannot open a folder, copy its path or retry. Tracking stays active. Select **Done**, complete the installation, then finish tracking and review your changes before saving.

## Keep recent versions

Under **Settings**, set **Versions to retain per project** to 1 through 20 or **Unlimited**. The default is three. Changing this setting alone removes nothing.

After a successful tracked installation or update, VIsta checks the project's Downloads and Staging copies together. It keeps the newest releases plus protected copies such as an older installed version. It skips files it cannot verify, including modified stages. Cleanup warnings leave the saved installation intact. Cancelled and failed installations leave packages alone.
