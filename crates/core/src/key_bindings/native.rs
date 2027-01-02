//! Read-only keyboard clues from installed plugins. Never load a library or
//! expose arbitrary strings. A fixed key query alone doesn't identify an action.
use super::*;
use object::{
    LittleEndian as LE, pe,
    read::pe::{Import, PeFile64},
};
use regex::bytes::Regex;
use std::sync::LazyLock;

#[derive(Clone, Serialize)]
pub struct Hint {
    owner: String,
    file: String,
    chord: String,
    kind: &'static str,
}

fn prompts(data: &[u8], out: &mut BTreeSet<(String, &'static str)>) {
    static PROMPT: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(
        r"(?i-u)\b(?:press +((?:(?:ctrl|alt|shift)\+){0,3}(?:F[0-9]{1,2}|Home|Insert|End|Delete|PageUp|PageDown)) +(?:to +)?(?:open|toggle|show)\b|((?:(?:ctrl|alt|shift)\+){0,3}(?:F[0-9]{1,2}|Home|Insert|End|Delete|PageUp|PageDown)) +(?:opens|toggles) +(?:the +)?menu\b)").unwrap()
    });
    static REGISTER: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(
        r"(?i-u): ((?:(?:ctrl|shift|alt)\+){0,3}(?:F[0-9]{1,2}|Home|Insert|End|Delete|PageUp|PageDown))(?: / ((?:(?:ctrl|shift|alt)\+){1,3}[A-Z]))? registered\b").unwrap()
    });
    for (pattern, kind) in [(&*REGISTER, "registration"), (&*PROMPT, "prompt")] {
        for caps in pattern.captures_iter(data).take(32) {
            for item in caps.iter().skip(1).flatten() {
                if let Ok(value) = std::str::from_utf8(item.as_bytes())
                    && let Some((_, key)) = chord(value)
                {
                    out.insert((key, kind));
                }
            }
        }
    }
}

fn imports(file: &PeFile64<'_>) -> BTreeSet<u32> {
    let mut slots = BTreeSet::new();
    let Some(table) = file.import_table().ok().flatten() else {
        return slots;
    };
    let Ok(items) = table.descriptors() else {
        return slots;
    };
    for item in items.take(256).flatten() {
        let Ok(module) = table.name(item.name.get(LE)) else {
            continue;
        };
        let user = module.eq_ignore_ascii_case(b"user32.dll");
        if !user && !module.eq_ignore_ascii_case(b"vicehook.dll") {
            continue;
        }
        let first = item.first_thunk.get(LE);
        let lookup = item.original_first_thunk.get(LE);
        let Ok(mut list) = table.thunks(if lookup == 0 { first } else { lookup }) else {
            continue;
        };
        for index in 0..2048 {
            let Ok(Some(t)) = list.next::<pe::ImageNtHeaders64>() else {
                break;
            };
            let Ok(Import::Name(_, name)) = table.import::<pe::ImageNtHeaders64>(t) else {
                continue;
            };
            if (if user {
                matches!(name, b"GetAsyncKeyState" | b"GetKeyState")
            } else {
                name == b"keyIsDown"
            }) && let Some(slot) = first.checked_add(index * 8)
            {
                slots.insert(slot);
            }
        }
    }
    slots
}

fn queries(data: &[u8], base: u32, slots: &BTreeSet<u32>, keys: &mut BTreeSet<String>) {
    if slots.is_empty() {
        return;
    }
    // x64 constant first argument, immediately followed by an indirect call.
    static QUERY: LazyLock<Regex> =
        LazyLock::new(|| Regex::new(r"(?s-u)\xb9.\x00\x00\x00\xff\x15....").unwrap());
    for m in QUERY.find_iter(data).take(4096) {
        let bytes = m.as_bytes();
        let offset = i32::from_le_bytes(bytes[7..11].try_into().unwrap());
        if let Some(slot) = base
            .checked_add(m.end() as u32)
            .and_then(|at| at.checked_add_signed(offset))
            && slots.contains(&slot)
            && let Some((_, key)) = keyboard::parse(&bytes[1].to_string(), true)
        {
            keys.insert(key);
        }
    }
}

fn inspect(bytes: &[u8]) -> Parsed {
    let mut result = Parsed::default();
    let Ok(file) = PeFile64::parse(bytes) else {
        return result;
    };
    if file.nt_headers().file_header.machine.get(LE) != pe::IMAGE_FILE_MACHINE_AMD64 {
        return result;
    }
    let slots = imports(&file);
    let mut keys = BTreeSet::new();
    let mut facts = BTreeSet::new();
    let mut budget = bytes.len();
    for section in file.section_table().iter().take(64) {
        let Ok(data) = section.pe_data(bytes) else {
            continue;
        };
        if data.len() > budget {
            break;
        }
        budget -= data.len();
        if section.name == *b".rdata\0\0" || section.name == *b".data\0\0\0" {
            prompts(data, &mut facts);
        } else if section.name == *b".text\0\0\0" {
            queries(data, section.virtual_address.get(LE), &slots, &mut keys);
        }
    }
    if keys.len() <= 24 {
        facts.extend(keys.into_iter().map(|k| (k, "query")));
    }
    for (key, kind) in facts.into_iter().take(48) {
        let mut f = Fact::new("pluginShortcut", &key, kind, "binary");
        f.context = "unknown";
        f.confidence = "default";
        result.facts.push(f);
    }
    result
}

pub(super) fn scan(s: &mut Scan<'_>) {
    let mut remaining = 192 * 1024 * 1024u64;
    for path in s.ctx.plugins.iter().take(512) {
        let id = lower(path);
        let Some(owner) = s.ctx.owners.get(&id).filter(|o| o.active) else {
            continue;
        };
        let Some(hash) = owner.file_digest.as_deref() else {
            continue;
        };
        let Ok(meta) = path.symlink_metadata() else {
            continue;
        };
        if !meta.is_file() || linked(&meta) || meta.len() > remaining.min(32 * 1024 * 1024) {
            continue;
        }
        remaining -= meta.len();
        let parsed = if let Some((prev, value)) = s.cache.0.get(&id)
            && prev == hash
        {
            value.clone()
        } else {
            let Ok(Some(data)) = workspace::regular(path, meta.len()) else {
                continue;
            };
            if sha256_bytes(&data) != hash {
                continue;
            }
            Arc::new(inspect(&data))
        };
        s.next.0.insert(id, (hash.into(), parsed.clone()));
        let configured = s.covered.contains(&owner.path);
        for f in &parsed.facts {
            if s.claims
                .values()
                .any(|a| a.owner_path == owner.path && a.chord == f.value)
            {
                continue;
            }
            if f.selector == "registration" && !configured {
                let mut fact = f.clone();
                if owner.label.eq_ignore_ascii_case("VanIty.asi") && f.value == "Home" {
                    fact.name = "openMenu".into();
                }
                fact.selector = format!("registration {}", f.value);
                s.claim(owner, &fact, &owner.path, hash);
            } else if s.report.hints.len() < 256 {
                s.report.hints.push(Hint {
                    owner: owner.project.clone().unwrap_or_else(|| owner.path.clone()),
                    file: owner.label.clone(),
                    chord: f.value.clone(),
                    kind: if f.selector == "query" {
                        "query"
                    } else {
                        "prompt"
                    },
                });
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn embedded_text_needs_evidence_and_queries_require_an_input_import() {
        assert!(inspect(b"MZPress Home to open").facts.is_empty());
        let mut clues = BTreeSet::new();
        prompts(
            b"Demo: Home / Ctrl+Shift+V registered\0F1 or F2\0Press F12 to open\0Press LB to open",
            &mut clues,
        );
        assert_eq!(
            clues,
            BTreeSet::from([
                ("Home".to_owned(), "registration"),
                ("Ctrl+Shift+V".to_owned(), "registration"),
                ("F12".to_owned(), "prompt")
            ])
        );
        let mut keys = BTreeSet::new();
        let mut bytes = [0xb9, 0x72, 0, 0, 0, 0xff, 0x15, 5, 0, 0, 0];
        queries(&bytes, 0x1000, &BTreeSet::from([0x1001]), &mut keys);
        assert!(keys.is_empty());
        queries(&bytes, 0x1000, &BTreeSet::from([0x1010]), &mut keys);
        assert_eq!(keys, BTreeSet::from(["F3".into()]));
        for key in [1, 2, 4, 5, 6, 0xc3] {
            bytes[1] = key;
            queries(&bytes, 0x1000, &BTreeSet::from([0x1010]), &mut keys);
        }
        assert_eq!(keys.len(), 1);
    }
}
