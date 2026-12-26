//! `gtavista-cli`: every engine function on the command line, for tests and automation.

use std::path::PathBuf;
use std::process::ExitCode;
use std::sync::atomic::AtomicBool;
use std::time::Duration;

use aviary_core::catalog::{OFFICIAL_ID, source_from_url};
use aviary_core::config::Origin;
use aviary_core::detect;
use aviary_core::engine::Action;
use aviary_core::model::localized;
use aviary_core::session::Session;
use clap::{Parser, Subcommand};

#[derive(Parser)]
#[command(name = "gtavista-cli", version = aviary_core::VERSION, about = "GTA VIsta on the command line")]
struct Cli {
    /// Install to work on (id or label); default: the active one.
    #[arg(long, global = true)]
    install: Option<String>,
    /// Print JSON instead of text.
    #[arg(long, global = true)]
    json: bool,
    #[command(subcommand)]
    cmd: Cmd,
}

#[derive(Subcommand)]
enum Cmd {
    /// Look for builds on this PC (or in one folder) and add them.
    Detect {
        /// Folder to look in instead of the quick scan.
        folder: Option<PathBuf>,
        /// Only list, do not add.
        #[arg(long)]
        dry_run: bool,
    },
    /// Show or import Americas Launcher's settings.
    Americas {
        #[arg(long)]
        import: bool,
    },
    /// List the installs GTA VIsta manages.
    Installs,
    /// Make an install the active one.
    Use {
        install: String,
    },
    /// List mods from all sources.
    List {
        /// Filter by text.
        query: Option<String>,
    },
    /// Show installed mods for the install.
    Installed,
    /// List manually installed files and suggested project matches without claiming any files.
    Manage,
    /// Install a mod (with the helpers it needs).
    Install {
        key: String,
        #[arg(long)]
        version: Option<String>,
        /// Answer a conflict by switching these mods off first.
        #[arg(long = "replace")]
        replace: Vec<String>,
    },
    Enable {
        key: String,
    },
    Disable {
        key: String,
        /// Also switch off mods that need this one.
        #[arg(long)]
        cascade: bool,
    },
    Update {
        /// Mod to update; default: all with an update.
        key: Option<String>,
    },
    /// Go back to the previous version.
    Rollback {
        key: String,
    },
    Uninstall {
        key: String,
        #[arg(long)]
        cascade: bool,
    },
    /// Manually placed mod files.
    Foreign {
        /// `{mods}/x.asi` to switch.
        path: Option<String>,
        #[arg(long)]
        off: bool,
        #[arg(long)]
        on: bool,
    },
    /// Finish or undo an interrupted change and check the files.
    Repair {
        /// Put back missing files of this mod.
        #[arg(long)]
        fix: Option<String>,
    },
    /// Play without mods: switch everything off (or back on with --off).
    SafeMode {
        #[arg(long)]
        off: bool,
    },
    /// Manage mod sources.
    Source {
        #[command(subcommand)]
        cmd: SourceCmd,
    },
}

#[derive(Subcommand)]
enum SourceCmd {
    List,
    /// Add a GitHub or GTA Hub project, or a mod catalog URL.
    Add {
        url: String,
        /// Public key of a mod list (base64), to verify its signature.
        #[arg(long)]
        key: Option<String>,
        #[arg(long)]
        name: Option<String>,
    },
    Remove {
        id: String,
    },
}

fn progress(done: u64, total: Option<u64>) {
    if let Some(t) = total.filter(|t| *t > 0) {
        eprint!("\r  downloading {:>3}%", done * 100 / t);
        if done >= t {
            eprintln!();
        }
    }
}

fn print<T: serde::Serialize>(json: bool, value: &T, text: impl FnOnce()) {
    if json {
        println!(
            "{}",
            serde_json::to_string_pretty(value).unwrap_or_default()
        );
    } else {
        text();
    }
}

fn main() -> ExitCode {
    let cli = Cli::parse();
    match run(cli) {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("error ({}): {e}", e.kind());
            ExitCode::from(match e.kind() {
                "game_running" => 3,
                "conflict" | "import_conflict" | "managed_elsewhere" => 4,
                "network" => 5,
                _ => 1,
            })
        }
    }
}

fn run(cli: Cli) -> aviary_core::Result<()> {
    let mut s = Session::open()?;
    let sel = cli.install.as_deref();
    match cli.cmd {
        Cmd::Detect { folder, dry_run } => {
            let builds = s.builds_offline();
            let found = match folder {
                Some(f) => detect::resolve_folder(&f, &builds),
                None => {
                    let stop = AtomicBool::new(false);
                    detect::scan(
                        &detect::default_scan_roots(),
                        &builds,
                        4,
                        Duration::from_secs(10),
                        &stop,
                        &|_| {},
                    )
                }
            };
            if !dry_run {
                for d in &found {
                    s.add_detected(d, Origin::Scan, None, None)?;
                }
                s.save()?;
            }
            print(cli.json, &found, || {
                for d in &found {
                    println!("{:<12} {:<40} {}", d.build_id, d.label, d.exe.display());
                }
                if found.is_empty() {
                    println!("no builds found");
                }
            });
        }
        Cmd::Americas { import } => {
            let Some(imp) = aviary_core::americas::detect() else {
                println!("Americas Launcher settings not found");
                return Ok(());
            };
            if import {
                let ids = s.import_americas()?;
                s.save()?;
                println!("imported {} build(s)", ids.len());
            }
            print(cli.json, &imp, || {
                println!("config: {}", imp.config_path.display());
                if let Some(g) = &imp.game_folder {
                    println!("game:   {}", g.display());
                }
                for c in &imp.candidates {
                    println!(
                        "{} {:<10} {:<22} {}{}",
                        if c.preferred { "*" } else { " " },
                        c.build_id,
                        c.label,
                        c.exe.display(),
                        c.mods_dir
                            .as_ref()
                            .map(|m| format!("  (mods: {})", m.display()))
                            .unwrap_or_default()
                    );
                }
            });
        }
        Cmd::Installs => {
            let active = s.config.active.clone();
            print(cli.json, &s.config.installs, || {
                for i in &s.config.installs {
                    let mark = if Some(&i.id) == active.as_ref() {
                        "*"
                    } else {
                        " "
                    };
                    println!(
                        "{mark} {} {:<10} {:<36} {}",
                        i.id,
                        i.build_id,
                        i.label,
                        i.exe.display()
                    );
                }
            });
        }
        Cmd::Use { install } => {
            let id = s
                .target(&s.builds_offline(), Some(&install))?
                .install
                .id
                .clone();
            s.config.active = Some(id);
            s.save()?;
        }
        Cmd::List { query } => {
            let cat = s.catalog();
            let q = query.unwrap_or_default().to_lowercase();
            let mods: Vec<_> = cat
                .mods
                .iter()
                .filter(|m| {
                    q.is_empty() || m.entry.name.to_lowercase().contains(&q) || m.key.contains(&q)
                })
                .collect();
            print(cli.json, &mods, || {
                for p in &cat.problems {
                    eprintln!("! {}: {} ({})", p.source_name, p.detail, p.kind);
                }
                for m in &mods {
                    let v = m.entry.latest().map(|v| v.version.as_str()).unwrap_or("-");
                    println!(
                        "{:<28} {:<10} {:<10?} {}",
                        m.key,
                        v,
                        m.trust,
                        localized(&m.entry.summary, "en")
                    );
                }
            });
        }
        Cmd::Manage => {
            let builds = s.builds_offline();
            let target = s.target(&builds, sel)?;
            let files = s.manage_scan(target, &s.catalog())?;
            print(cli.json, &files, || {
                for f in &files {
                    let project = f
                        .link
                        .as_ref()
                        .map(|l| l.url.as_str())
                        .unwrap_or("unlinked");
                    println!(
                        "{}  {}  {}  {} candidate(s)",
                        f.path,
                        f.installed_version.as_deref().unwrap_or("-"),
                        project,
                        f.candidates.len()
                    );
                }
            });
        }
        Cmd::Installed => {
            let builds = s.builds_offline();
            let t = s.target(&builds, sel)?;
            let st = s.engine.state(t)?;
            print(cli.json, &st, || {
                for m in st.mods.values() {
                    println!(
                        "{} {:<28} {:<12} {} file(s)",
                        if m.enabled { "on " } else { "off" },
                        m.key,
                        m.version,
                        m.files.len()
                    );
                }
                if let Some(sm) = &st.safe_mode {
                    println!("safe mode since {}", sm.since);
                }
            });
        }
        Cmd::Install {
            key,
            version,
            replace,
        } => {
            let cat = s.catalog();
            let builds = cat.builds.clone();
            let t = s.target(&builds, sel)?;
            let plan = s.engine.plan_install(t, &cat, &key, version.as_deref())?;
            if let Some(why) = &plan.blocked {
                return Err(aviary_core::Error::Invalid(why.clone()));
            }
            let unresolved: Vec<_> = plan
                .conflicts
                .iter()
                .filter(|c| !replace.contains(&c.other_key))
                .collect();
            if let Some(c) = unresolved.first() {
                return Err(aviary_core::Error::Conflict(format!(
                    "{} and {} use the same spot; pass --replace {} to switch {} off",
                    c.new_name, c.other_name, c.other_key, c.other_name
                )));
            }
            for w in &plan.warnings {
                eprintln!("note: {}", serde_json::to_string(w).unwrap_or_default());
            }
            let r = s.engine.apply(t, &cat, &plan.steps, &replace, &progress)?;
            print(cli.json, &r, || {
                for d in &r.done {
                    println!("{d}");
                }
                for (k, h) in &r.how_to_use {
                    if let Some(text) = h.get("en") {
                        println!("{k}: {text}");
                    }
                }
            });
        }
        Cmd::Enable { key } => {
            let builds = s.builds_offline();
            let r = s
                .engine
                .set_enabled(s.target(&builds, sel)?, &key, true, false, &[])?;
            print(cli.json, &r, || println!("on: {key}"));
        }
        Cmd::Disable { key, cascade } => {
            let builds = s.builds_offline();
            let r = s
                .engine
                .set_enabled(s.target(&builds, sel)?, &key, false, cascade, &[])?;
            print(cli.json, &r, || {
                println!("off: {key}");
                for f in &r.changed_files {
                    println!("  left alone (changed by you): {f}");
                }
            });
        }
        Cmd::Update { key } => {
            let cat = s.catalog();
            let builds = cat.builds.clone();
            let t = s.target(&builds, sel)?;
            let st = s.engine.state(t)?;
            let keys: Vec<String> = match key {
                Some(k) => vec![k],
                None => st.mods.keys().cloned().collect(),
            };
            for k in keys {
                let plan = s.engine.plan_install(t, &cat, &k, None)?;
                if plan.steps.iter().all(|p| p.action == Action::Nothing) {
                    continue;
                }
                s.engine.update(t, &cat, &k, None, &progress)?;
                println!("updated: {k}");
            }
        }
        Cmd::Rollback { key } => {
            let cat = s.catalog();
            let builds = cat.builds.clone();
            let t = s.target(&builds, sel)?;
            let prev = s.engine.previous_version(t, &cat, &key)?.ok_or_else(|| {
                aviary_core::Error::NotFound(format!("no earlier version of {key}"))
            })?;
            s.engine.update(t, &cat, &key, Some(&prev), &progress)?;
            println!("{key} is back at {prev}");
        }
        Cmd::Uninstall { key, cascade } => {
            let builds = s.builds_offline();
            let r = s.engine.uninstall(s.target(&builds, sel)?, &key, cascade)?;
            print(cli.json, &r, || {
                for d in &r.done {
                    println!("{d}");
                }
                for f in &r.changed_files {
                    println!("  kept in backups (changed by you): {f}");
                }
            });
        }
        Cmd::Foreign { path, off, on } => {
            let builds = s.builds_offline();
            let t = s.target(&builds, sel)?;
            if let Some(p) = path {
                if on == off {
                    return Err(aviary_core::Error::Invalid("pass --on or --off".into()));
                }
                s.engine.set_foreign_enabled(t, &p, on)?;
            }
            let list = s.engine.foreign(t)?;
            print(cli.json, &list, || {
                for f in &list {
                    println!("{} {}", if f.enabled { "on " } else { "off" }, f.path);
                }
            });
        }
        Cmd::Repair { fix } => {
            let builds = s.builds_offline();
            let t = s.target(&builds, sel)?;
            if let Some(k) = fix {
                let cat = s.catalog();
                s.engine.fix(t, &cat, &k, &progress)?;
            }
            let r = s.engine.repair(t)?;
            print(cli.json, &r, || {
                match r.recovery {
                    Some(x) => println!("interrupted change: {x:?}"),
                    None => println!("no interrupted change"),
                }
                for p in &r.problems {
                    println!("{:?}: {} ({})", p.kind, p.path, p.name);
                }
                if r.roots_missing {
                    println!("the build folder is gone");
                }
            });
        }
        Cmd::SafeMode { off } => {
            let builds = s.builds_offline();
            let t = s.target(&builds, sel)?;
            if off {
                s.engine.safe_mode_off(t)?;
                println!("mods are back on");
            } else {
                let sm = s.engine.safe_mode_on(t)?;
                println!(
                    "switched off {} mod(s) and {} manually placed file(s)",
                    sm.ours.len(),
                    sm.foreign.len()
                );
            }
        }
        Cmd::Source { cmd } => match cmd {
            SourceCmd::List => {
                println!("{OFFICIAL_ID:<32} GTA VIsta (official, signed)");
                for src in &s.config.sources {
                    println!(
                        "{:<32} {} {}",
                        src.id,
                        src.name,
                        if src.enabled { "" } else { "(off)" }
                    );
                }
            }
            SourceCmd::Add { url, key, name } => {
                let mut src = source_from_url(&url, key)?;
                if let Some(name) = name {
                    src.name = name;
                }
                if let Some(existing) = s.config.sources.iter().find(|x| x.matches(&src)) {
                    println!("already added: {}", existing.id);
                } else {
                    println!("added: {}", src.id);
                    s.config.add_source(src);
                    s.save()?;
                }
            }
            SourceCmd::Remove { id } => {
                s.config.sources.retain(|x| x.id != id);
                s.save()?;
            }
        },
    }
    Ok(())
}
