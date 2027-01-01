# GTA VIsta

VIsta helps players manage projects, prepare releases and check what is installed for each game.

## Language

**Project**\
A mod, framework or companion application that a player manages as one unit. A project can include several files and share a **Dependency** with other projects.

**Runner**\
The software that runs the game, such as VODKA or LARP. Different runners can use different folders and loaders for the same **Project**.

**Installed version**\
The version of a **Project** present in the selected game or linked application, as detected by VIsta or recorded by the player. A project can be present while its version remains unknown.

**Mixed versions**\
Files belonging to one **Project** point to conflicting releases, so there is no single reliable **Installed version**. A **Dependency** with its own version does not create this conflict.

**Latest release**\
The newest available release of a **Project** known to VIsta. When a source cannot be refreshed, the most recent information is labelled *Last known*.

**Selected release**\
The release the player is working with in Project Details. It can differ from both the **Installed version** and the **Latest release**.

**Release tag**\
The label an author gives a release of a **Project**. Authors can reuse a tag, so two downloads with the same tag can contain different files.

**Up to date**\
The installed copy of a **Project** matches its **Latest release** according to the available evidence or a **Player confirmation**. The project can still have other issues.

**Player confirmation**\
A player's judgment that an installed **Project** corresponds to a particular release, including any accepted local modifications. This is distinct from recording an **Installed version** or independently verifying the files.

**Version evidence**\
The information that supports a conclusion about an **Installed version** or its relationship to a release. It can include matching files, an installation record or a **Player confirmation**.

**Installation completeness**\
Whether all files required for the chosen installation of a **Project** are present and verified. The **Installed version** can be known even when a required file is missing.

**Completeness unknown**\
VIsta cannot establish which files the chosen installation of a **Project** requires. This can remain true even after a successful scan of every folder.

**Incomplete installation**\
An installation with at least one required file confirmed missing. A file that VIsta could not inspect leaves its status uncertain.

**Incomplete check**\
A check that could not establish the state of one or more files, for example because a folder was inaccessible. An incomplete check alone cannot establish an **Incomplete installation**.

**Modified installation**\
An installed copy of a **Project** whose files differ from the release the player used. A player can confirm an intentional change while retaining the original release as a reference.

**Replacement release**\
A download whose contents the author has changed while retaining the same **Release tag**. A replacement can be available even when the version number has stayed the same.

**Missing release**\
A previously available release that repeated successful checks of the source can no longer find. Its disappearance alone does not establish an **Author safety warning**.

**Needs review**\
A **Project** or mod source has at least one issue that still needs the player's attention. An available **Update** alone does not qualify.

**Reviewed issue**\
A particular issue the player has examined and chosen to accept while its circumstances remain unchanged. Acknowledging a warning says nothing about the safety or compatibility of a **Project**.

**Source notification**\
A message about a problem checking a mod source. It can appear even when the source has no downloadable release and no **Project** card.

**Dismissed notification**\
A **Source notification** the player has chosen to hide while the same problem continues. Dismissing it leaves the underlying problem and its review status unchanged.

**Reinstall**\
Installing the same release of a **Project** again. The **Selected release** matches the **Installed version**.

**Verified reinstall**\
A **Reinstall** reported by the player where VIsta independently verified the expected files after **Installation tracking**. Verification establishes the resulting file contents even when no changes were observed.

**Update**\
Installing a **Selected release** that is newer than the **Installed version**.

**Update path**\
The steps an author gives for moving from a particular **Installed version** or range of versions to the **Selected release**. Different starting versions can require different backups or cleanup.

**Downgrade**\
Installing a **Selected release** that is older than the **Installed version**.

**Staged package**\
A separate working copy of a downloaded release prepared for inspection and manual installation. It can exist before the player installs anything.

**Installation type**\
The way a player can set up the **Selected release**, such as running a batch installer or copying a folder. It can differ from the method used for the **Installed version**.

**Installation type override**\
A player's correction to the suggested **Installation type** for a particular package. A project preference extends that choice to future releases.

**Installation tracking**\
A comparison of game files before and after a player performs an installation. The end of tracking records when observation stopped, which may differ from the actual installation time.

**Author safety warning**\
An explicit notice from a project's author withdrawing a release or advising players against running a particular installer. A general explanation of antivirus detections alone falls outside this definition.

**Portable application**\
A program run from a permanent folder chosen by the player. Its **Installed version** can change independently of the game plugins it supplies.

**Dependency**\
A component a **Project** needs to run or to provide an optional feature. Its own version and requirements can differ from the project's.

**Bundled dependency**\
A **Dependency** supplied in a project's release. Its presence in the **Staged package** tells the player what is included, while a separate check establishes what is installed.

**Installer-managed dependency**\
A **Dependency** that the project's installer handles for the player. A **Bundled dependency** may still require the player to copy or install it separately.

**Shared dependency**\
A **Dependency** used by more than one **Project** in a game. Replacing a shared component can affect all of them.

## Key Bindings

**Key binding**\
A key or key combination that triggers an action in a **Project** or **Runner**. The action may only be available in a particular mode, such as when a menu is open.

**Configured binding**\
A **Key binding** found in a recognized local setting. A saved choice can override a **Default binding**.

**Declared binding**\
A **Key binding** that a script checks directly. The action may depend on other conditions, such as whether tracking is enabled.

**Documented binding**\
A **Key binding** described by a project's author for a particular action. The player's **Configured binding** or **Observed binding** may differ from the documentation.

**Default binding**\
The **Key binding** a **Project** or **Runner** supplies when the player has made no other choice. The player's current key may differ.

**Observed binding**\
A player's account of a key press and its effect in one game. The player can identify the responsible **Project** or **Runner** later.

**Activation context**\
The circumstances in which a **Key binding** can trigger its action, such as during gameplay or while a particular menu is open.

**Available key**\
A function key that a complete check of the selected game finds unused, both alone and with modifiers. An unresolved **Binding discrepancy** can rule out an otherwise available key.

**Partial binding scan**\
A check of the selected game's key bindings that could not cover all sources VIsta was expected to check. Bindings found during the scan can still be inspected, but the scan cannot establish which keys are **Available keys**.

**Needs verification**\
A status for a source VIsta checked but could not determine a shortcut from, such as a script that chooses a key at runtime.

**Editable binding**\
A **Key binding** with a single, recognized setting that VIsta can change directly. Some other bindings can only be changed in the **Project** itself.

**Binding customization**\
A player's chosen **Key binding** for an action. The choice can still be known after an **Update** replaces the active setting.

**Binding discrepancy**\
A disagreement about which key triggers a single action, such as an **Observed binding** of F3 and a **Configured binding** of F4. A **Key conflict** involves multiple actions.

**Shared configuration**\
A set of settings used by more than one **Project** or game. Changing a **Key binding** there can affect more than one installation.

**Archived observation**\
An **Observed binding** kept after its **Project** is removed. It can be checked again if the player reinstalls the project.

**Key conflict**\
An overlap where strong evidence indicates that two or more active **Key bindings** can respond to the same key press in the same situation.

**Possible key conflict**\
Two or more **Key bindings** may respond to the same key press, but their current keys or activation conditions are uncertain.

**Contextual overlap**\
Multiple **Key bindings** share a key, but distinct modes or modifier requirements keep the actions separate.

**Reviewed overlap**\
A group of **Key bindings** the player has chosen to keep together for one game. The keys stay unchanged, and a change to the group or its evidence can bring the warning back.
