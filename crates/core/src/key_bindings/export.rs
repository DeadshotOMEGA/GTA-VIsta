//! Build exports from the validated game report, never from arbitrary markup.
use super::*;
use serde::Deserialize;
#[derive(Deserialize)]
pub struct Export {
    pub format: String,
    pub current: bool,
    pub ids: Vec<String>,
    pub available: Option<Vec<keyboard::KeyId>>,
    #[serde(default)]
    pub labels: BTreeMap<String, [String; 2]>,
}
fn html(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}
fn csv(s: &str) -> String {
    format!(
        "\"{}{}\"",
        if s.trim_start().starts_with(['=', '+', '@', '-']) || s.starts_with(['\t', '\r', '\n']) {
            "'"
        } else {
            ""
        },
        s.replace('"', "\"\"")
    )
}
fn clean(v: &str) -> String {
    if v.contains(":\\") || v.contains(":/") && !v.starts_with("https://") || v.contains("\\\\") {
        "[private]".into()
    } else {
        crate::paths::redact(v)
    }
}
fn sanitize(v: &mut serde_json::Value) {
    match v {
        serde_json::Value::String(s) => *s = clean(s),
        serde_json::Value::Array(items) => items.iter_mut().for_each(sanitize),
        serde_json::Value::Object(items) => items.values_mut().for_each(sanitize),
        _ => {}
    }
}
pub fn render(r: &Report, q: &Export) -> Result<Vec<u8>> {
    let mut rows =
        vec![["Project", "Key", "Action", "Context", "Status", "Evidence"].map(String::from)];
    let all = q.format == "json" || !q.current;
    let mut actions: Vec<_> = r
        .actions
        .iter()
        .filter(|a| {
            if all {
                a.active || q.format == "json"
            } else {
                q.ids.contains(&a.id)
            }
        })
        .collect();
    if !all {
        actions.sort_by_key(|a| q.ids.iter().position(|v| v == &a.id))
    }
    for a in actions {
        let mut status = "active";
        for g in r.groups.iter().filter(|g| g.participants.contains(&a.id)) {
            status = if g.reviewed { "reviewed" } else { g.kind };
            if !g.reviewed && g.kind != "contextual" {
                break;
            }
        }
        let label = q.labels.get(&a.id);
        rows.push([
            clean(label.map_or(&a.provider, |x| &x[0])),
            a.alternate
                .as_ref()
                .map_or_else(|| a.chord.clone(), |k| format!("{} / {k}", a.chord)),
            clean(label.map_or(&a.name, |x| &x[1])),
            a.context.into(),
            if a.active {
                status.into()
            } else {
                "inactive".into()
            },
            a.confidence.into(),
        ])
    }
    if !all && let Some(keys) = &q.available {
        for k in keys {
            let label = keyboard::label(*k).ok_or_else(stale)?;
            if !r.complete
                || r.actions.iter().any(|a| {
                    a.active
                        && (a.key == *k
                            || a.alternate
                                .as_ref()
                                .and_then(|s| chord(s))
                                .is_some_and(|v| v.0 == *k))
                })
            {
                return Err(stale());
            }
            rows.push([
                "".into(),
                label.into_owned(),
                "".into(),
                "".into(),
                "available".into(),
                "".into(),
            ])
        }
    }
    match q.format.as_str() {
        "json" => {
            let mut v = serde_json::json!({"schema":1,"install":r.install_id,"entries":r.workspace.data.entries,"preferences":r.workspace.data.preferred,"bindings":rows});
            sanitize(&mut v);
            serde_json::to_vec_pretty(&v).map_err(|_| workspace::invalid())
        }
        "csv" => Ok(format!(
            "\u{feff}{}\r\n",
            rows.iter()
                .map(|row| row.iter().map(|s| csv(s)).collect::<Vec<_>>().join(","))
                .collect::<Vec<_>>()
                .join("\r\n")
        )
        .into_bytes()),
        "html" => {
            let mut out = String::from(
                "<!doctype html><html lang=en><meta charset=utf-8><title>GTA VIsta · Key Bindings</title><style>body{font:14px system-ui;margin:3em;color:#152434}table{border-collapse:collapse;width:100%}td,th{text-align:left;border-bottom:1px solid #ccd;padding:8px}td:nth-child(2){font-weight:bold;color:#00675e}tr{break-inside:avoid}</style><h1>GTA VIsta · Key Bindings</h1><table>",
            );
            for (i, row) in rows.iter().enumerate() {
                let tag = if i == 0 { "th" } else { "td" };
                out.push_str("<tr>");
                for v in row {
                    out.push_str(&format!("<{tag}>{}</{tag}>", html(v)))
                }
                out.push_str("</tr>")
            }
            out.push_str("</table></html>");
            Ok(out.into_bytes())
        }
        _ => Err(stale()),
    }
}
