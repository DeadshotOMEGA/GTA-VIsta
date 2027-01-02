# What VIsta can learn from The One

> **Scope update** · The recommendations below record the original investigation. The selected work is [keyboard-only discovery and manual entry](keyboard-discovery.md). Controller and mouse views, companion files, runtime remapping, profiles and The One integration are outside its scope.

Research note, 1 January 2027. Compared VIsta 0.2.3 (`ff50267`) with [The One at 959898b](https://github.com/Rafa-Arkano/The-One-GTA6/tree/959898b044a4c76f9ba4a323e3e564789affc7b3). These are proposals. The tests below exercised VIsta's parser in isolation with synthetic inputs. No game, loader or third-party executable was run.

**First fix the cases where controller buttons appear on the keyboard. Then add ViceHook Lua detection and make author-supplied companion files read-only.** All three improvements work without installing The One.

## What the two editions do

| Edition | Useful behavior | Implication for VIsta |
| --- | --- | --- |
| [Desktop 0.4.0](https://github.com/Rafa-Arkano/The-One-GTA6/blob/959898b044a4c76f9ba4a323e3e564789affc7b3/Binding.cs) | Infers devices and actions from INI, CFG, TOML and JSON. Supports a manual file picker, one-value edits, backups and stale-file checks. | Borrow device recognition and a targeted way to investigate a missing action. The manual picker can also surface unrelated settings. Keep VIsta's [editing limits](key-bindings-design.md#19-support-a-defined-set-of-configuration-formats). |
| [In-game RC3](https://github.com/Rafa-Arkano/The-One-GTA6/blob/959898b044a4c76f9ba4a323e3e564789affc7b3/ingame/README.md#L44-L85) | Combines settings, script declarations, author labels, plugin hints and runtime input reports. Supports three profiles of per-module input rules. Direct file edits apply to every profile. | Read the evidence VIsta can verify offline. A saved rule may be dormant. Only the loader can establish which supported input paths a plugin uses during play. |

VIsta already searches by key, project, action and source, previews edits, keeps backups, checks staged installs and distinguishes actual, possible and context-dependent overlap. Retain its [conflict groups](../crates/core/src/key_bindings/review.rs). The One's [overlay comparison](https://github.com/Rafa-Arkano/The-One-GTA6/blob/959898b044a4c76f9ba4a323e3e564789affc7b3/ingame/TheOne.h#L228-L246) returns the first matching action in another module.

## Reproduced in VIsta

I compiled the existing [parser](../crates/core/src/key_bindings/parse.rs) and [keyboard decoder](../crates/core/src/key_bindings/keyboard.rs) in a temporary Rust harness. These results precede owner matching, deduplication, conflict review and editor checks.

| Synthetic input | Current parser output | Desired behavior |
| --- | --- | --- |
| JSON with `controls.keyboard.Jump = "A"`, `controls.gamepad.Jump = "A"`, `controls.gamepad.Back = "Back"` and `controls.gamepad.Menu = "LB+Y"` | Two keyboard A facts, one Backspace, no chord | Only the first entry occupies keyboard A. Preserve the other three as controller inputs. |
| CFG with `[Controls]`, `menu_key=F4`, `menu_pad=X`, `pad_input=0` | Active keyboard F4 and X | Keep F4. Exclude X from keyboard checks. For a verified schema where the flag disables the pad, show the pad entry as inactive. |
| INI with `[Gamepad]` and `Jump=A` alongside `[Keyboard]` and `Jump=F2` | Only F2 | Show both on their own devices. A standalone gamepad section behaves differently from one nested under controls today. |
| Lua with `vh.hotkey("F4", openMap)`, `vh.key_down("K")` or `vh.key_pressed("F8")` in separate samples | All three silent misses. A comparison sample using `is_key_down('F5')` worked. | Show read-only script evidence with the source line and trigger type. |
| `Demo.asi.theone.ini` with `[Keyboard]` and `OpenMap=F4`, then `[Gamepad]` and `OpenMap=RB` | F4 classified as a setting, RB absent | Associate both with the adjacent Demo.asi as author descriptions of original controls. |
| `TheOne.ini` with profile B and a saved remap | No facts | Show a saved rule separately from the underlying setting. |
| `keys.ini` containing only `OpenPanel=F5` | No facts. The same action under a TOML keyboard section worked. | Offer the filename as a clue during manual review. A filename alone should never authorize a write. |

## Suggested implementation order

### 1. Keep each device separate

Start in `parse.rs` before calling `setting_chord`. Check the full section path and explicit device fields such as `menu_pad` before accepting a keyboard value. A generic parent such as `controls` must not override a nested `gamepad` section. Leave ambiguous fields for review. Preserve the original text and avoid treating bare `Button` or a single letter as proof of a controller.

For the first patch, keep clear non-keyboard fields out of keyboard conflicts, availability, suggestions, edits and [staged checks](../crates/core/src/key_bindings/staged.rs). Follow with **Keyboard**, **Mouse** and **Controller** views in [Key Bindings](../app/src/screens/KeyBindings.tsx). Keep the existing keyboard IDs and review history. Compare normalized inputs within a device, including in exports and manual observations. Show recognizable chords such as LB + Y, mouse buttons and unbound states. Use [The One's decoder](https://github.com/Rafa-Arkano/The-One-GTA6/blob/959898b044a4c76f9ba4a323e3e564789affc7b3/ingame/Catalog.h#L28-L118) as a reference. Only equate aliases when the mod's format supports them.

### 2. Add read-only Lua declarations and author labels

The One [recognizes literal Lua hotkeys and excludes companion fields from its overlay editor](https://github.com/Rafa-Arkano/The-One-GTA6/blob/959898b044a4c76f9ba4a323e3e564789affc7b3/ingame/Catalog.h#L135-L165). Extend VIsta's existing comment and string masking to recognize literal ViceHook calls. [ViceHook's API](https://github.com/0x000NULL/vicehook/blob/fff999e942b24118bc78e134df35dad3e30047b2/docs/wiki/lua-keys-and-frames.md#functions) distinguishes a registered shortcut, a held key and a new press. A hotkey fires with the menu closed. A nil callback removes it. Avoid guessing the action for anonymous callbacks, dynamic values or conditional registrations.

Recognize `*.asi.theone.ini` and `*.dll.theone.ini` before general INI handling. Match the exact sibling filename in the [scanner](../crates/core/src/key_bindings.rs). Keep unmatched files as unverified evidence. Never offer **Edit in VIsta** for these labels. Prefer a verified local setting when it differs, and show both sources in the drawer.

Regression cases should include commented-out calls, strings containing code, unregistering a hotkey, a disabled plugin, a missing sibling and the same action described in both a companion and a real configuration. Count one action when its identity is established.

### 3. Show saved remaps for users who already have The One

Follow the read-only [LootGoblin integration](../crates/core/src/key_bindings/lootgoblin.rs) as a model. [RC3's rule reader](https://github.com/Rafa-Arkano/The-One-GTA6/blob/959898b044a4c76f9ba4a323e3e564789affc7b3/ingame/TheOne.h#L36-L60) uses numeric profiles 0, 1 and 2. The corresponding sections are `[Demo.asi]`, `[2:Demo.asi]` and `[3:Demo.asi]`.

For example, this saved rule means pressing F8 can supply F4 to Demo.asi on supported input paths.

```ini
[TheOne]
Profile=1
[2:Demo.asi]
VK115=119
```

Show **Open map · Original F4 · Profile B uses F8 · Runtime unverified**. List other actions in that module that use F4. A rule affects all of them. Keep the original setting intact and flag possible overlap on F8 without declaring F4 available. Check profile switches, stale files after uninstall, identical plugin names in different folders, unsupported codes and absent loaders. Inactive profiles should contribute no active conflicts.

### 4. Offer targeted discovery for unknown DLL and ASI inputs

Consider a **Look for input hints** action for an unknown plugin. The One reads [embedded prompts](https://github.com/Rafa-Arkano/The-One-GTA6/blob/959898b044a4c76f9ba4a323e3e564789affc7b3/ingame/Hints.h) and [some fixed input queries](https://github.com/Rafa-Arkano/The-One-GTA6/blob/959898b044a4c76f9ba4a323e3e564789affc7b3/ingame/FixedKeys.h). A prompt can be obsolete and a query can be incidental. Show **Possible input · action unknown** with a way to record an observation. Keep hints out of automatic conflict counts and edits. Bound file reads, skip links, cache by file identity and never load the plugin. Keep this separate from VIsta's [loader identification](../crates/core/src/frameworks/pe.rs).

## Keep runtime changes out of the initial work

RC3 replaces ViceHook 0.36.0 with an unsigned experimental build. VIsta already [coordinates the ViceHook copy used by VISE](../crates/core/src/engine.rs#L2438-L2440). Replacing it would change how managed mods run. None of the proposed discovery work requires that replacement, a new overlay or automatic rewrites of scripts and configuration files.
