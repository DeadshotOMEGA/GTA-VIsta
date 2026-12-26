# Keyboard groups and LootGoblin in Preview 33

Windows x64, 0.1.1-preview.33. Screenshots use sample data.

## Choose a key

**Key Bindings** still opens on F1 through F12. Switch groups to see F13 through F24, letters and digits, punctuation, navigation keys or the numeric keypad. Use Ctrl, Alt and Shift to capture a combination. The top row and keypad have separate identities. Hover over a key for its full name.

![Expanded keyboard with N assigned](preview-33-expanded.png)

Existing function-key reviews and backups carry forward. A format may support fewer keys than the keyboard can show. Preview an edit before saving. A key appearing in the list does not mean the mod supports writing it. Staged checks use the same keyboard names.

## Check LootGoblin Tracker

Link a LootGoblin Tracker 1.7.x copy for the selected runner. VIsta reads the native keyboard settings from that copy's server/config.json. It checks the target runner, native overlay mode, pause state and active auto_tracker.asi before counting conflicts. An inactive plugin or disabled shortcut does not create an active conflict. Other versions or unreadable settings can leave gaps in a scan.

Open a binding to see the settings source. Change it inside LootGoblin Tracker under **Settings > Native > Keyboard**, then rescan in VIsta. VIsta does not write to LootGoblin's live configuration. Script shortcuts, including an independent telemetry action, can still appear separately.

![Linked shortcut and configuration instructions](preview-33-linked.png)
