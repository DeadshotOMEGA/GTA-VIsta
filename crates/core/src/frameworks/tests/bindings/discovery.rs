use super::*;

#[test]
fn keyboard_only_for_scans_and_user_selected_files() {
    let w = world();
    let json = r#"{"controls":{"gamepad":{"menu":"Back","Jump":"A"},"controller":{"next":"Right"},
      "mouse":{"jump":"X"},"keyboard":{"Jump":"A"},"menu_pad":"X","PadLeft":"Left",
      "sensitivity":2,"apiKey":"F7","secret":{"key":"F9"},
      "other":[{"device":"gamepad","key":"Y"},{"device":"keyboard","key":"F13"}]}}"#;
    w.put("plugins/Device.json", json);
    w.put("plugins/Other.asi.theone.ini", "[Keyboard]\nmenu=F15");
    let r = observe(&w);
    let mut keys: Vec<_> = r
        .actions
        .iter()
        .filter(|a| a.evidence.iter().any(|e| e.path.ends_with("Device.json")))
        .map(|a| a.chord.as_str())
        .collect();
    keys.sort();
    assert_eq!(keys, ["A", "F13"]);
    assert!(!r.actions.iter().any(|a| a.chord == "F15"));
    let ctx = Context::new(&w.session, &w.scan(), "1".into()).unwrap();
    let selected = w.temp.path().join("MyMod.cfg");
    fs::write(&selected,"[Gamepad]\nMenu=Back\n[Custom]\nShowMap=Shift+F6\napi_key=Z\nsize=115\nexit=Home\njump_pad=A").unwrap();
    let before = w.snapshot();
    let out = serde_json::to_value(keys::inspect_config(&ctx, &selected).unwrap()).unwrap();
    assert_eq!(out["file"], "MyMod.cfg");
    assert_eq!(
        out["rows"],
        serde_json::json!([["Custom.ShowMap", "Shift+F6"], ["Custom.exit", "Home"]])
    );
    assert_eq!(w.snapshot(), before);
    for bad in ["bad.json", "bad.dll", "bad.ini"] {
        let path = w.temp.path().join(bad);
        fs::write(
            &path,
            if bad == "bad.ini" {
                vec![0; 2 * 1024 * 1024 + 1]
            } else {
                b"bad".to_vec()
            },
        )
        .unwrap();
        assert!(keys::inspect_config(&ctx, &path).is_err());
    }
}

#[test]
fn lua_registration_polling_and_parallel_declarations() {
    let w = world();
    w.put(
        "scripts/sample.lua",
        r#"
        -- vh.hotkey("F5", ignored)
        print('vh.key_pressed("F9")')
        vh.hotkey("F14", OpenPanel)
        vh.hotkey("F15", function() show() end)
        vh.hotkey("F16", old)
        vh.hotkey("F16", nil)
        vh.hotkey(someKey, dynamic)
        if vh.key_pressed("HOME") then View() end
        if vh.key_down('K') then Keep() end
        if gamepad.is_down("B") then Back() end
        local KEY, PAD = "F3", {"LB","B"}
        if vise.input.is_down(KEY) then Sliders() end
    "#,
    );
    let r = observe(&w);
    let mut rows = r
        .actions
        .iter()
        .filter(|a| a.active && a.evidence.iter().any(|e| e.path.ends_with("sample.lua")))
        .map(|a| (a.chord.as_str(), a.name.as_str()))
        .collect::<Vec<_>>();
    rows.sort();
    assert_eq!(
        rows,
        [
            ("F14", "OpenPanel"),
            ("F15", "luaHotkey"),
            ("F3", "Sliders"),
            ("Home", "View"),
            ("K", "Keep")
        ]
    );
}

#[test]
fn read_only_game_settings_follow_rebinds_and_keep_eatme_actions_separate() {
    let mut w = world();
    w.session.config.installs[0].build_id = "larp-more-better".into();
    for dir in ["scripts/.data", "scripts/lib", "plugins/Kerosene", "mfg"] {
        fs::create_dir_all(w.exe.join(dir)).unwrap();
    }
    fs::create_dir_all(w.mods.join("PersistentCars")).unwrap();
    w.put("scripts/agiis_euphoria.luau", "local cfg = {}");
    w.put(
        "scripts/.data/agiis_euphoria.json",
        r#"{"cfg":"mode=0;menu_vk=112;volume=20"}"#,
    );
    w.put(
        "scripts/eatme.luau",
        r#"if vise.input.just_pressed(KEY_EAT) then
    if not vise.input.is_down("SHIFT") then
        eat_next()
    elseif meal then
        throw_meal()
    end
end"#,
    );
    w.put(
        "scripts/lib/eatme_keys.luau",
        "-- input\nreturn {eat = 'F6',}",
    );
    w.put("custom/PersistentCars.asi", "plugin");
    w.put("custom/PersistentCars/PersistentCars.ini", "menu=F2");
    w.put("mfg/MFGUnlocker.dll", "plugin");
    w.put("RTX40MFG-UI.ini", "[Overlay]\nToggleKey=113");
    w.put("plugins/Kerosene.asi", "menu");
    w.put(
        "plugins/Kerosene/settings.ini",
        "menu_key=auto\nnoclip_key=none\nspooner_key=none",
    );
    w.put("plugins/beige-shapewear.asi", "menu");
    w.put("plugins/beige-shapewear-keys.ini", "key=F5\npad=A");
    let before = w.snapshot();
    let r = observe(&w);
    assert_eq!(w.snapshot(), before);
    for (provider, key) in [
        ("agiis_euphoria.luau", "F1"),
        ("PersistentCars.asi", "F2"),
        ("MFG Unlocker", "F2"),
        ("Kerosene.asi", "F4"),
        ("beige-shapewear.asi", "F5"),
        ("eatme.luau", "F6"),
        ("eatme.luau", "Shift+F6"),
    ] {
        assert!(
            r.actions
                .iter()
                .any(|a| a.active && a.provider == provider && a.chord == key),
            "{provider} {key}"
        );
    }
    assert!(r.groups.iter().any(|g| g.key == 2 && g.kind == "conflict"));
    assert!(
        r.groups
            .iter()
            .any(|g| g.key == 6 && g.kind == "contextual")
    );
    w.put("scripts/lib/eatme_keys.luau", "return {eat = 'M'}");
    w.put(
        "scripts/.data/agiis_euphoria.json",
        r#"{"cfg":"menu_vk=36"}"#,
    );
    w.put(
        "plugins/Kerosene/settings.ini",
        "menu_key=F17\nnoclip_key=none\nspooner_key=none",
    );
    let r = observe(&w);
    for key in ["M", "Shift+M", "Home", "F17"] {
        assert!(
            r.actions.iter().any(|a| a.active && a.chord == key),
            "{key}"
        );
    }
    assert!(
        !r.actions
            .iter()
            .any(|a| a.key == 6 || a.key == 1 || (a.provider == "Kerosene.asi" && a.key == 4))
    );
}
