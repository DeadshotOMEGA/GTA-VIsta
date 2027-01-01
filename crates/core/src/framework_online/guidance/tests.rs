//! Synthetic excerpts from the heading patterns in docs/project-details-readme-audit.md.
use super::*;

#[test]
fn linked_and_comparison_readmes() {
    let examples = [
        (
            "Wardrobe",
            "<a id=\"install\"></a>\n<img alt=\"Install\">\nRun setup\n### Update\nKeep packs\n### Remove\nskip",
            "setup",
            "packs",
        ),
        (
            "VanIty",
            "## Installation\nCopy files\nWhen updating keep settings",
            "files",
            "settings",
        ),
        (
            "Boatworks",
            "## Install\nExtract\n### Updating from an older version?\nBack up saves",
            "Extract",
            "saves",
        ),
        (
            "Gloves",
            "## Install\nCopy mod\n**Updating from 2.0?**\nKeep saves\n**Updating from 1.2.5 or older?**\nRemove old files",
            "Copy",
            "old files",
        ),
        (
            "Baggage",
            "## Install\nCopy\n**Updating from 1.9.7 or older?** Back up saves",
            "Copy",
            "1.9.7",
        ),
        (
            "ExtendedShops",
            "<a name='install'>\n> Scanner note\n<details>\n<summary>Install by hand, update, uninstall</summary>\n**By hand:** Copy\n**Update:** Back up\n**Uninstall:** skip\n</details>",
            "Copy",
            "Back up",
        ),
        (
            "Logos",
            "## Install\nSetup.bat\nTo update from an older version repeat step one\nTo uninstall run Desinstaller.bat skip",
            "Setup",
            "step one",
        ),
        (
            "SumoNoir",
            "## Installation\nUse setup\n<details>\n<summary>Updating and removing</summary>\nReplace files\n\nTo remove skip\n</details>",
            "setup",
            "Replace",
        ),
        (
            "TAMED",
            "## INSTALLATION\nBackup\n### Vodka\nCopy\n### LARP\nExtract\n**🔄 Update:** Keep config\nUninstall: skip",
            "Extract",
            "config",
        ),
        (
            "Show Me",
            "## Installing\nSee releases for instructions",
            "releases",
            "",
        ),
        (
            "ViceNative",
            "## Install\nVerify game\nTo update replace ASI",
            "Verify",
            "ASI",
        ),
        (
            "Garages",
            "## Requirements\n### Install phone-kit\nPrerequisite\n## Install\nMain\n### Source checkout\nskip",
            "Main",
            "",
        ),
        (
            "Rich Presence",
            "## Quick Install\n### Windows\nRun Setup tool\n~~~\n## Update\nskip\n~~~\n## Manual Installation (optional)\nCopy\n## How to Update\nMerge",
            "Setup",
            "Merge",
        ),
        (
            "DriveHUD",
            "## Before you start\nWindows only\n## Download (no building)\nUse installer\n### By hand\nCopy folders\n## Updating\nPreserve data",
            "folders",
            "Preserve",
        ),
        (
            "Cars",
            "## Requirements\nVISE\n## Install\nCars.asi and Cars folder\n## Known issues\nUpdate skip",
            "Cars folder",
            "",
        ),
        (
            "Phone",
            "## Install\nMain package\n## Developer tutorial\nInstall skip",
            "Main",
            "",
        ),
        (
            "Fishing",
            "## Release status\nDo not run the installer.",
            "",
            "",
        ),
        (
            "GPS",
            "## Install\nExtract\nTo update replace. To remove skip",
            "Extract",
            "replace",
        ),
        (
            "Weather",
            "## Install\nGeneral\n### Under VODKA\nLayout\n### Under PengVIn\nOther",
            "Layout",
            "",
        ),
        (
            "VISE",
            "## Install (30 Seconds)\n### Windows\n| VODKA | setup |\n## Installing Mods\nskip\n## SDK Setup\nskip",
            "setup",
            "",
        ),
        (
            "HUD",
            "## Installation\n> [!WARNING]\n> Backup\n1. Put scripts",
            "Backup",
            "",
        ),
        ("Make Way", "## Installation\nCopy\nCheck log", "log", ""),
        (
            "Outfits",
            "## Install\n### Easy way\nRun Setup tool\n### By hand\nCopy\n## Settings\nPreserve older config",
            "Copy",
            "config",
        ),
        ("RemoveStore", "# Readme\nOnly works with builds", "", ""),
        (
            "Volume",
            "## Install\nNeeds: VISE\n\nCopy files. To remove skip\n## Build\nskip",
            "files",
            "",
        ),
        (
            "Homestead",
            "## Install\n### Windows\nStandalone\n## Updates and removal\nUse updater\n### Remove\nskip",
            "Standalone",
            "updater",
        ),
        (
            "Meters",
            "## Install in 1 minute\nOne\n## Other\nskip\n## Install with VISE\nTwo",
            "Two",
            "",
        ),
        (
            "LootGoblin",
            "## First launch with Lite\nRun Setup tool\n## First launch with Full\nStart\n## Updates and troubleshooting\nReplace\n### Diagnostics\nskip",
            "Start",
            "Replace",
        ),
        (
            "FPV",
            "## What you need\nVISE\n## Install\n| shaders | folder |",
            "shaders",
            "",
        ),
        (
            "Replay",
            "## Install\nReload\nTo update the mod later reload\n## Example\nskip",
            "Reload",
            "reload",
        ),
        (
            "Installer",
            "Run setup.exe\n## Build Windows\nskip",
            "setup.exe",
            "",
        ),
    ];
    assert_eq!(examples.len(), 31);
    for (name, text, install, update) in examples {
        let guide = parse(text);
        for (task, want) in [(Task::Install, install), (Task::Update, update)] {
            let items: Vec<_> = guide.parts.iter().filter(|p| p.task == task).collect();
            assert!(
                if want.is_empty() {
                    items.is_empty()
                } else {
                    items.iter().any(|p| p.text.contains(want))
                },
                "{name} {task:?} {want} {items:?}"
            );
        }
        assert!(
            guide.parts.iter().all(|p| !p.text.contains("skip")),
            "{name} {guide:?}"
        );
        assert_eq!(guide.warning.is_some(), name == "Fishing");
    }
}

#[test]
fn withdrawal_and_untrusted_text() {
    for explicit in [
        "Do not run the installer.",
        "This release has been withdrawn.",
        "The installer distribution is under security review.",
        "Please do not run\nthe flagged executable.",
    ] {
        assert!(parse(explicit).warning.is_some(), "{explicit}");
    }
    for benign in [
        "The installer may trigger antivirus.",
        "Do not run setup.exe twice.",
        "Do not use the installer as administrator.",
        "~~~\nDo not run the installer\n~~~",
        "<!-- do not use this release -->",
    ] {
        assert!(parse(benign).warning.is_none(), "{benign}");
    }
    let g = parse(
        "## Installation\n<script>hidden</script>\n1. [Read](https://example.org) and back up\n> [!CAUTION]\n2. Copy file.dll\u{202e}\n## Uninstall\nRemove all",
    );
    assert_eq!(
        g.parts[0].text,
        "1. Read and back up\n!CAUTION\n2. Copy file.dll"
    );
    assert!(parse(&format!("INSTALL\n{}", "à".repeat(30_000))).clipped);
}
#[test]
fn packaged_text_and_prerequisite_scopes() {
    let g = parse(
        "INSTALLER\nLancer le fichier\nMETTRE A JOUR\nRemplacer\nENLEVER\nEffacer\nINSTALL\nRun setup\nUPDATE\nReplace\nUNINSTALL\nDelete",
    );
    assert_eq!(g.parts.len(), 4);
    assert_eq!(g.parts[1].task, Task::Update);
    assert_eq!(g.parts[3].text, "Replace");
    let g = parse("## Requirements\n### Install phone-kit\nCompanion\n## Install\nMain");
    assert_eq!(g.parts[0].task, Task::Prerequisites);
    assert_eq!(g.parts[1].text, "Main");
}

#[test]
fn dependency_versions_are_separate_from_package_withdrawals() {
    let cached = "The installer opens the right folder. - Or VISE 1.0.0. VISE 0.9.10 and 0.9.8 work too. Please do not use 0.9.0:";
    let mut legacy = Guide {
        warning: Some(cached.into()),
        ..Default::default()
    };
    legacy.scope_legacy_warning();
    assert!(legacy.warning.is_none());
    assert_eq!(legacy.dependency_warnings[0].component, "vise");
    assert_eq!(legacy.dependency_warnings[0].version, "0.9.0");

    let guide = parse(
        "Install.bat opens the right folder.\n- VISE 1.0.0 and 0.9.8 work too. Please do not use 0.9.0:\nThe menu may not open.",
    );
    assert!(guide.warning.is_none());
    assert_eq!(guide.dependency_warnings.len(), 1);
    assert_eq!(guide.dependency_warnings[0].version, "0.9.0");

    let other =
        parse("Do not use ScriptHook VI v0.4.0. Do not run the installer from this release.");
    assert_eq!(other.dependency_warnings[0].component, "shvi");
    assert_eq!(other.dependency_warnings[0].version, "0.4.0");
    assert!(
        other
            .warning
            .as_deref()
            .unwrap()
            .contains("Do not run the installer")
    );
}
