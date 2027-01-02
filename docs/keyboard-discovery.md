# Keyboard discovery and manual entry

Open **Key Bindings** for the selected game and choose **Rescan**. The scanner checks keyboard inputs. A controller's A or Back button can look like the A or Backspace key, so VIsta checks the section, field and device information before interpreting the value. Ambiguous formats can still require a manual check.

## Find a missing shortcut

1. Choose **Inspect config** and select one local INI, CFG, JSON, TOML or XML file. VIsta accepts UTF-8 files up to 2 MiB and skips links. You can also open the picker inside **Add Binding**.
2. Filter by field or key. Select a result to fill in the form. Check the project, action, key and modifiers. The wider search can find values that only happen to look like keyboard shortcuts.
3. Choose **Save binding** to record the observation for the selected game. VIsta leaves the original file alone. The observation is a snapshot. If you change the mod's key, check the observation again.

For a missing DLL or ASI shortcut, open **Plugin hints** when available. A plugin might check a key for navigation or display an outdated prompt. Verify what happens in the game, select the hint and give the action a name. Hints stay out of availability and conflict calculations until saved. An explicit embedded shortcut registration can appear separately as a default, which can differ from the current key.

You can also select a key, choose **Add Binding**, and use **Press a key** or the keyboard grid. Choose the installed project when possible. For an unknown project, you can give the mod a display name. To document two actions on one key, save each separately.

## How to read the results

| Evidence | What it means |
| --- | --- |
| Configured | A recognized setting supplies the key. Only supported settings with a verified owner and exact write location offer editing. |
| Declared | A script checks or registers a key. Activation can depend on another condition. |
| Default | A version guide, an automatic setting or a plugin registration suggests the key. |
| Observed | A player saved the shortcut after reviewing it. |

### LarpMoreBetter 0.8.1 example

| Key | Source of the assignment |
| --- | --- |
| Home | VISE Menu's saved virtual key and VanIty's embedded registration. The possible overlap needs confirmation in game. |
| F1 | Euphoria's saved menu key in VISE script storage. |
| F2 | MFG Unlocker's overlay toggle and Persistent Cars' menu setting. Both can respond. |
| F3 | True Hulls checks a key declared alongside its controller combination. |
| F4 | Kerosene's automatic menu key on this runner. A recognized explicit key takes precedence. |
| F5 | Beige Shapewear's keyboard setting. |
| F6 and Shift+F6 | EatMe reads the key from its Lua library and checks Shift in the script. Eating and discarding are separate branches. |
| F7, F9, F10 | Runner defaults for camera perspective, performance overlay and settings. |
| F11 | Achievements' configuration in the runner's data folder. |

The scanner never runs scripts or loads plugins. It recognizes a subset of Lua and Luau literals, named constants and ViceHook calls. Dynamic bindings can be missed. The optional evidence from native files covers a limited set of x64 keyboard queries and English prompts. It checks at most 512 installed plugin entries, 32 MiB per file and 192 MiB in total. An empty result does not guarantee a free key.
