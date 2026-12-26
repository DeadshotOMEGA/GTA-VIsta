//! Review compares complete inventories. A diff alone omits unchanged originals.
use super::*;
use crate::inventory::{Inventory, InventoryFile};

#[derive(Clone, Debug, Serialize, PartialEq, Eq)]
pub struct InstallationConflict {
    pub id: String,
    pub kind: String,
    pub original: String,
    pub extra: String,
    pub first_loader: String,
    pub second_loader: String,
    pub change: String,
}
pub(super) fn capture(s: &Session, id: &str) -> Result<Inventory> {
    let builds = s.builds_offline();
    let t = crate::frameworks::target(s, &builds, id)?;
    crate::inventory::observe(s, t, &s.engine.state(t)?)
}
fn same(a: &InventoryFile, b: &InventoryFile) -> bool {
    a.eligible && a.loader == b.loader && a.sha256 == b.sha256 && a.location == b.location
}
pub(super) fn compare(before: &Inventory, after: &Inventory) -> Vec<InstallationConflict> {
    let first: BTreeMap<_, _> = before.files.iter().map(|f| (&f.path, f)).collect();
    let last: BTreeMap<_, _> = after.files.iter().map(|f| (&f.path, f)).collect();
    after
        .conflicts
        .iter()
        .filter_map(|c| {
            let a = *last.get(&c.a)?;
            let b = *last.get(&c.b)?;
            let prior = |f: &InventoryFile| first.get(&f.path).is_some_and(|p| same(p, f));
            let (original, extra) = if prior(b) && !prior(a) {
                (b, a)
            } else {
                (a, b)
            };
            let change = if prior(original) && prior(extra) {
                "existing"
            } else if !before.warnings.is_empty() || !after.warnings.is_empty() {
                "incomplete"
            } else if !prior(original) {
                "both"
            } else if let Some(prev) = first.get(&extra.path) {
                if !prev.eligible {
                    "enabled"
                } else {
                    "overwrite"
                }
            } else {
                "added"
            };
            Some(InstallationConflict {
                id: c.id.clone(),
                kind: c.kind.into(),
                original: original.path.clone(),
                extra: extra.path.clone(),
                first_loader: original.loader.into(),
                second_loader: extra.loader.into(),
                change: change.into(),
            })
        })
        .collect()
}
pub(super) fn stamp(s: &Session, id: &str, observed: &Inventory) -> Result<String> {
    Ok(sha256_bytes(
        format!(
            "{}{:?}{:?}{:?}",
            crate::locations::current(s, id)?.fingerprint,
            observed.roots,
            observed.warnings,
            observed.conflicts.iter().map(|c| &c.id).collect::<Vec<_>>()
        )
        .as_bytes(),
    ))
}
