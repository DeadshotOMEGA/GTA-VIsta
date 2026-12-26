//! Resolve local evidence against signed, advisory rules. A project match can
//! identify a dependency without giving it permission to move or enable files.
use super::*;
use crate::framework_rules::{Conflict, ModRule, Need};
use semver::Version;

pub(super) fn add_issue(
    report: &mut FrameworkReport,
    code: &str,
    severity: &str,
    component: Option<&str>,
    path: Option<&str>,
    detail: String,
) {
    let (title, action) = match code {
        "wardrobe_vise_090" => (
            "Wardrobe pause menu issue",
            "Update VISE to 0.9.1, then rerun Wardrobe Studio’s installer.",
        ),
        "stash_gameinput" => (
            "Controller input unavailable",
            "Try keyboard controls or review Too Much Baggage 1.9.7.",
        ),
        "loader_conflict" => (
            "Two ViceHook loaders detected",
            "Check which loader should supply ViceHook.",
        ),
        "duplicate" => (
            "Duplicate plugin",
            "Keep one active copy after reviewing both paths.",
        ),
        "missing" => (
            "Required component missing",
            "Check the mod’s requirements and enable or download its provider.",
        ),
        "minimum" => (
            "Framework version too old",
            "Review the minimum version before updating.",
        ),
        "failed" => ("Plugin failed to load", "Review the latest session log."),
        "mismatch" => (
            "Manifest mismatch",
            "Review the installed files and rescan.",
        ),
        _ => (
            "Compatibility issue",
            "Check the author’s compatibility notes.",
        ),
    };
    let id = format!(
        "{code}:{}:{}",
        component.unwrap_or_default(),
        path.unwrap_or_default()
    )
    .to_ascii_lowercase();
    if !report.issues.iter().any(|i| i.id == id) {
        report.issues.push(Issue {
            id,
            severity: severity.into(),
            title: title.into(),
            action: action.into(),
            detail,
            component: component.map(str::to_owned),
            path: path.map(str::to_owned),
        });
    }
}

#[derive(Debug)]
struct Provider {
    id: String,
    status: String,
    version: Option<String>,
    provides: Vec<String>,
    parent: Option<String>,
}

struct Requirement {
    need: Need,
    reason: String,
    inferred: bool,
}

fn version(text: &str) -> Option<Version> {
    Version::parse(text.trim_start_matches('v')).ok()
}

pub(super) struct Analysis<'a> {
    ctx: &'a Context<'a>,
    providers: Vec<Provider>,
    competing_loaders: bool,
}

impl<'a> Analysis<'a> {
    pub fn new(ctx: &'a Context<'a>, report: &FrameworkReport, competing_loaders: bool) -> Self {
        let providers = report
            .components
            .iter()
            .map(|c| Provider {
                id: c.id.clone(),
                status: c.status.clone(),
                version: c.version.clone(),
                provides: c.provides.clone(),
                parent: c.parent.clone(),
            })
            .collect();
        Self {
            ctx,
            providers,
            competing_loaders,
        }
    }

    fn lookup(&self, id: &str) -> Option<&Provider> {
        self.providers.iter().find(|p| p.id == id)
    }

    fn requirement(&self, fact: Requirement, plugin_folder: bool) -> Dependency {
        let need = fact.need;
        let desired = need.any_of[0].clone();
        let candidates = need.any_of.iter().flat_map(|id| {
            self.providers
                .iter()
                .filter(move |p| &p.id == id || p.provides.contains(id))
                .map(move |p| (id, p))
        });
        let mut result = Dependency {
            id: desired,
            provider: None,
            min: need.min.clone(),
            optional: need.optional,
            status: if fact.inferred {
                "unconfirmed"
            } else {
                "missing"
            }
            .into(),
            evidence: fact.reason,
        };
        let mut score = 0;
        for (id, p) in candidates {
            let usable = matches!(p.status.as_str(), "loaded" | "detected");
            let parent_ok = p.parent.as_ref().is_none_or(|id| {
                self.lookup(id)
                    .is_some_and(|v| matches!(v.status.as_str(), "loaded" | "detected"))
            });
            let (rank, status) = if fact.inferred || p.status == "unknown" {
                (2, "unconfirmed")
            } else if !usable {
                (1, "missing")
            } else if !parent_ok {
                (2, "unconfirmed")
            } else if let Some(min) = need.min.as_deref().and_then(version) {
                match p.version.as_deref().and_then(version) {
                    Some(current) if current >= min => (4, "satisfied"),
                    Some(_) => (3, "conflict"),
                    None => (2, "unconfirmed"),
                }
            } else {
                (4, "satisfied")
            };
            // An ASI with SHVI exports can be hosted by VISE in plugins/.
            // A native DLL with a direct library import has no such guarantee.
            let priority =
                rank * 2 + u8::from(plugin_folder && p.id.starts_with("vise-") && p.id != *id);
            if priority > score {
                score = priority;
                result.id.clone_from(id);
                result.provider = Some(p.id.clone());
                result.status = status.into();
            }
        }
        if result.id == "vicehook" && self.competing_loaders {
            result.status = "warning".into();
            result.evidence.push_str(" · Multiple ViceHook providers");
        }
        result
    }

    fn facts(&self, file: &File, component: Option<&str>, facts: &mut Vec<Requirement>) {
        let mut add = |id: &str, source: &str, inferred: bool| {
            if component == Some(id) || !self.ctx.rules.frameworks.iter().any(|rule| rule.id == id)
            {
                return;
            }
            if let Some(other) = facts
                .iter_mut()
                .find(|r| r.need.any_of.iter().any(|part| part == id))
            {
                if !inferred && !other.reason.contains(source) {
                    other.reason.push_str(" · ");
                    other.reason.push_str(source);
                }
                return;
            }
            facts.push(Requirement {
                need: Need {
                    any_of: vec![id.into()],
                    ..Default::default()
                },
                reason: source.into(),
                inferred,
            });
        };
        if let Some(owner) = file
            .owner
            .as_ref()
            .and_then(|key| self.ctx.state.mods.get(key))
        {
            for id in &owner.requires {
                add(id, "Deployment requirement", false);
            }
            if let Some(host) = &owner.host {
                add(&host.helper, "Deployment host", false);
            }
        }
        if let Some(pe) = &file.signature {
            for name in &pe.imports {
                // Match an exact library name, never a substring of an arbitrary file.
                let id = match name.as_str() {
                    "vicehook.dll" => "vicehook",
                    "vise_core.dll" => "vise",
                    "scripthookvi.dll" => "shvi",
                    "uikit.dll" => "uikit",
                    "kerosene.asi" => "kerosene",
                    _ => continue,
                };
                add(id, &format!("PE import: {name}"), false);
            }
            for (export, id) in [
                ("vise_plugin_init", "vise"),
                ("shvi_plugin_load", "shvi"),
                ("kerosene_addon_info", "kerosene"),
                ("kerosene_addon_init", "kerosene"),
            ] {
                if pe.exports(export) {
                    add(id, &format!("PE export: {export}"), false);
                }
            }
        }
        if file.name.ends_with(".luau") && file.loader == "vise" {
            add(
                "vise-luau",
                "Luau script in the runner’s scripts folder",
                false,
            );
        }
        if file.loader == "shvi" && file.name.ends_with(".asi") {
            add("shvi", "ScriptHook VI plugin directory", false);
        }
        if facts.is_empty() && component.is_none() {
            let inferred = if file.loader == "vise" {
                Some("vise")
            } else if file.loader == "native" && file.name.ends_with(".dll") {
                Some("native")
            } else {
                None
            };
            if let Some(id) = inferred {
                facts.push(Requirement {
                    need: Need {
                        any_of: vec![id.into()],
                        ..Default::default()
                    },
                    reason: "Inferred from the file location only".into(),
                    inferred: true,
                });
            }
        }
    }

    pub fn resolve(
        &self,
        file: Option<&File>,
        component: Option<&str>,
        needs: &[Need],
        conflicts: &[Conflict],
        active: bool,
        report: &mut FrameworkReport,
    ) -> Vec<Dependency> {
        let mut facts: Vec<_> = needs
            .iter()
            .cloned()
            .map(|need| Requirement {
                need,
                reason: "Signed compatibility rule".into(),
                inferred: false,
            })
            .collect();
        if let Some(f) = file {
            self.facts(f, component, &mut facts);
        }
        let path = file.map(|f| f.token.as_str());
        let subject = path.or(component).unwrap_or_default();
        let plugin_folder = file.is_some_and(|f| f.loader == "vise");
        let mut dependencies: Vec<_> = facts
            .into_iter()
            .map(|f| self.requirement(f, plugin_folder))
            .collect();
        // A generic compatibility provider cannot discover a plugin inside the
        // standalone runtime's own tree. Resolve the host at this exact location.
        if let Some(f) = file.filter(|f| f.loader == "shvi" && f.name.ends_with(".asi"))
            && let Some(row) = report
                .inventory
                .files
                .iter()
                .find(|row| row.path == f.token)
            && let Some(dep) = dependencies.iter_mut().find(|d| d.id == "shvi")
        {
            let bridge = row.location.starts_with(&report.inventory.roots.plugins);
            dep.provider = row.eligible.then(|| {
                if bridge {
                    "vise-shvi".into()
                } else {
                    "shvi".into()
                }
            });
            dep.status = if !row.eligible {
                "missing"
            } else if dep.min.is_some() {
                "unconfirmed"
            } else {
                "satisfied"
            }
            .into();
            dep.evidence.push_str(if bridge {
                " · ScriptHookVI bridge in VISE plugins"
            } else {
                " · Standalone runtime in the same native folder"
            });
        }
        if !active {
            return dependencies;
        }
        for d in dependencies.iter().filter(|d| !d.optional) {
            let provider = d.provider.as_deref().unwrap_or(&d.id);
            if d.status == "missing" {
                add_issue(
                    report,
                    "missing",
                    "error",
                    Some(provider),
                    path,
                    format!(
                        "{subject} requires {}. No enabled provider was found.",
                        d.id
                    ),
                );
            } else if d.status == "conflict" {
                add_issue(
                    report,
                    "minimum",
                    "warning",
                    Some(provider),
                    path,
                    format!(
                        "{subject} requires {} {} or later.",
                        d.id,
                        d.min.as_deref().unwrap_or_default()
                    ),
                );
            }
        }
        for conflict in conflicts {
            let Some(p) = self.lookup(&conflict.id) else {
                continue;
            };
            if !matches!(p.status.as_str(), "detected" | "loaded")
                || conflict
                    .version
                    .as_ref()
                    .is_some_and(|v| version(v) != p.version.as_deref().and_then(version))
            {
                continue;
            }
            let detail = if conflict.code == "wardrobe_vise_090" {
                "VISE 0.9.0 can leave the Wardrobe pause-menu row unresponsive.".into()
            } else {
                format!("{subject} has a known incompatibility with {}.", p.id)
            };
            add_issue(
                report,
                &conflict.code,
                "warning",
                Some(&p.id),
                path,
                detail.clone(),
            );
            for d in &mut dependencies {
                if d.provider
                    .as_deref()
                    .and_then(|id| self.lookup(id))
                    .is_some_and(|v| v.id == p.id || v.parent.as_ref() == Some(&p.id))
                {
                    d.status = "warning".into();
                    d.evidence.push_str(" · ");
                    d.evidence.push_str(&detail);
                }
            }
        }
        dependencies
    }

    fn rule(&self, file: &File) -> Option<&ModRule> {
        let matching = |r: &&ModRule| r.files.iter().any(|n| n.eq_ignore_ascii_case(&file.name));
        if let Some(url) = &file.project {
            let canonical = RepositoryLinks::primary_for(self.ctx.links, url);
            // A project can ship a main mod, a native archive helper and a
            // separate pause-menu plugin, each with different requirements.
            if let Some(helper) = self.ctx.rules.mods.iter().filter(matching).find(|r| {
                r.project.is_none()
                    && r.sources.iter().any(|s| {
                        crate::forge::Repo::parse(s)
                            .is_some_and(|repo| repo.web().eq_ignore_ascii_case(canonical))
                    })
            }) {
                return Some(helper);
            }
            let mut rules = self.ctx.rules.mods.iter().filter(|r| {
                r.project
                    .as_ref()
                    .is_some_and(|u| u.eq_ignore_ascii_case(canonical))
            });
            if let Some(exact) = rules.clone().find(matching) {
                return Some(exact);
            }
            let first = rules.next()?;
            return rules.next().is_none().then_some(first);
        }
        let mut candidates = self.ctx.rules.mods.iter().filter(matching);
        let first = candidates.next()?;
        candidates.next().is_none().then_some(first)
    }

    pub fn mod_report(&self, file: &File, report: &mut FrameworkReport) -> ModReport {
        let rule = self.rule(file);
        let mut evidence = file.evidence.clone();
        let mut status = file.status();
        let mut installed = file.version.clone();
        if let Some(event) = self.ctx.event(file) {
            evidence.push(format!("vise.log: {}", event.text));
            status = event.status;
            if installed.is_none() {
                installed.clone_from(&event.version);
            }
        }
        if file.loader != "shvi"
            && self.ctx.unique_enabled(file)
            && let Some((v, source)) = self.ctx.log.separate_version(&file.name, file.modified)
        {
            evidence.push(source.into());
            installed.get_or_insert_with(|| v.into());
        }
        if let Some(r) = rule {
            evidence.push(format!("Signed rule: {}", r.id));
        }
        let active = matches!(status, "detected" | "loaded");
        let mut needs = rule.map(|r| r.requires.clone()).unwrap_or_default();
        if let Some(key) = &file.owner
            && let Some(c) = self.ctx.catalog.get(key)
            && c.trust == crate::catalog::Trust::Checked
        {
            for req in &c.entry.requires {
                if self.ctx.rules.frameworks.iter().any(|f| f.id == req.id)
                    && !needs.iter().any(|n| n.any_of.contains(&req.id))
                {
                    needs.push(Need {
                        any_of: vec![req.id.clone()],
                        min: req.min.clone(),
                        optional: false,
                    });
                }
            }
        }
        let deps = self.resolve(
            Some(file),
            None,
            &needs,
            rule.map_or(&[], |r| r.conflicts.as_slice()),
            active,
            report,
        );
        if let (Some(rule), Some(build)) = (rule, report.build.as_deref())
            && active
            && !rule.builds.is_empty()
            && !rule.builds.iter().any(|v| v == build)
        {
            add_issue(
                report,
                "conflict",
                "warning",
                None,
                Some(&file.token),
                format!(
                    "{} lists game build {}. Observed build {build}.",
                    rule.name,
                    rule.builds.join(" or ")
                ),
            );
        }
        ModReport {
            path: file.token.clone(),
            name: rule.map(|r| r.name.clone()).unwrap_or_else(|| {
                file.token
                    .rsplit('/')
                    .next()
                    .unwrap_or_default()
                    .to_string()
            }),
            project: file
                .project
                .clone()
                .or_else(|| rule.and_then(|r| r.project.clone())),
            version: installed,
            status: status.into(),
            dependencies: deps,
            evidence,
        }
    }
}
