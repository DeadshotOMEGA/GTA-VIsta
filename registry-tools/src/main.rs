//! Tools for the GTA VIsta registry, used by curators and by the registry's CI:
//! `validate`, `build-index`, `sign`, `verify`, `keygen`, `draft`, `scout` and `watch`.

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use aviary_core::archive;
use aviary_core::catalog::{GhRelease, pick_asset};
use aviary_core::crypto;
use aviary_core::forge::{self, Repo};
use aviary_core::guess::guess;
use aviary_core::model::{Asset, BuildsFile, Index, ModEntry, ModKind, ModVersion, SCHEMA, Text};
use aviary_core::net::{Fetched, Http, Net};
use aviary_core::rules;
use aviary_core::validate;
use clap::{Parser, Subcommand};
use serde::{Deserialize, Serialize};

#[derive(Parser)]
#[command(name = "registry-tools", version = aviary_core::VERSION, about = "GTA VIsta registry tools")]
struct Cli {
    #[command(subcommand)]
    cmd: Cmd,
}

#[derive(Subcommand)]
enum Cmd {
    /// Check builds.json and every mods/*.json. With --download also fetch and check the archives.
    Validate {
        #[arg(default_value = ".")]
        registry: PathBuf,
        #[arg(long)]
        download: bool,
        /// Only check these mod files (e.g. the ones a pull request changes).
        #[arg(long)]
        only: Vec<PathBuf>,
        /// The change comes from outside the curators: the selected files may only place files
        /// (no programs, installers or ini changes).
        #[arg(long)]
        community: bool,
    },
    /// Fill in screenshots from each mod's GitHub README (entries without images only, unless
    /// --force). Badges, logos and icons are skipped. When the README shows none, pictures
    /// stored in the repository are used: a banner or cover first, then screenshots.
    Images {
        #[arg(default_value = ".")]
        registry: PathBuf,
        #[arg(long)]
        id: Option<String>,
        #[arg(long)]
        force: bool,
        #[arg(long, default_value_t = 4)]
        max: usize,
    },
    /// Add other GitHub releases of listed mods as extra versions (newer ones always, older ones up
    /// to --max), when the newest listed
    /// version's rules fit them unchanged. Downloads each to check it.
    Versions {
        #[arg(default_value = ".")]
        registry: PathBuf,
        /// Only this mod id.
        #[arg(long)]
        id: Option<String>,
        /// Keep at most this many versions per mod.
        #[arg(long, default_value_t = 5)]
        max: usize,
    },
    /// Merge builds.json and mods/*.json into dist/index.json.
    BuildIndex {
        #[arg(default_value = ".")]
        registry: PathBuf,
        #[arg(long, default_value = "dist")]
        out: PathBuf,
        /// Add GitHub download counts and repo ages (needs network).
        #[arg(long)]
        stats: bool,
    },
    /// Sign dist/index.json. The secret key comes from GTAVISTA_SIGNING_KEY or --key-file.
    Sign {
        #[arg(default_value = "dist/index.json")]
        index: PathBuf,
        #[arg(long)]
        key_file: Option<PathBuf>,
    },
    /// Check index.json against index.json.sig and a public key.
    Verify {
        #[arg(default_value = "dist/index.json")]
        index: PathBuf,
        #[arg(long)]
        public_key: String,
    },
    /// Make a new signing key pair.
    Keygen {
        /// Where to write the secret key (keep it out of any repository).
        #[arg(long)]
        secret_out: PathBuf,
    },
    /// Draft a mods/<id>.json from a GitHub release or a local zip, with guessed file placement.
    Draft {
        /// owner/repo or https://github.com/owner/repo
        #[arg(long)]
        repo: String,
        #[arg(long)]
        tag: Option<String>,
        /// Use this local zip instead of downloading (tests); --url gives its download link.
        #[arg(long)]
        zip: Option<PathBuf>,
        #[arg(long)]
        url: Option<String>,
        /// Prefer the asset whose name contains this (e.g. larp).
        #[arg(long)]
        asset: Option<String>,
        #[arg(long)]
        out: Option<PathBuf>,
    },
    /// Search GitHub for new mods and flag suspicious ones. Never downloads release files.
    Scout {
        #[arg(default_value = ".")]
        registry: PathBuf,
        /// Only repos pushed since this date (YYYY-MM-DD).
        #[arg(long)]
        since: Option<String>,
        /// Extra repos to check (owner/repo), e.g. known test cases.
        #[arg(long)]
        repo: Vec<String>,
        #[arg(long)]
        json: Option<PathBuf>,
    },
    /// Check listed mods for newer releases, or diff two archives' file lists.
    Watch {
        #[arg(default_value = ".")]
        registry: PathBuf,
        /// Compare two zips instead (old new).
        #[arg(long, num_args = 2)]
        diff: Option<Vec<PathBuf>>,
        /// Mark every version of a mod whose repository is gone as unavailable, in its file.
        #[arg(long)]
        mark_gone: bool,
    },
}

type Res<T> = Result<T, String>;

fn main() -> ExitCode {
    match run(Cli::parse()) {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("error: {e}");
            ExitCode::FAILURE
        }
    }
}

fn err<E: std::fmt::Display>(e: E) -> String {
    e.to_string()
}

fn run(cli: Cli) -> Res<()> {
    match cli.cmd {
        Cmd::Validate {
            registry,
            download,
            only,
            community,
        } => validate_cmd(&registry, download, &only, community),
        Cmd::Versions { registry, id, max } => versions_cmd(&registry, id.as_deref(), max),
        Cmd::Images {
            registry,
            id,
            force,
            max,
        } => images_cmd(&registry, id.as_deref(), force, max),
        Cmd::BuildIndex {
            registry,
            out,
            stats,
        } => build_index(&registry, &out, stats),
        Cmd::Sign { index, key_file } => {
            let key = match key_file {
                Some(f) => fs::read_to_string(f).map_err(err)?,
                None => std::env::var("GTAVISTA_SIGNING_KEY")
                    .map_err(|_| "set GTAVISTA_SIGNING_KEY or pass --key-file".to_string())?,
            };
            let bytes = fs::read(&index).map_err(err)?;
            let sig = crypto::sign(key.trim(), &bytes).map_err(err)?;
            fs::write(sig_path(&index), sig).map_err(err)?;
            println!("signed {}", index.display());
            Ok(())
        }
        Cmd::Verify { index, public_key } => {
            let bytes = fs::read(&index).map_err(err)?;
            let sig =
                fs::read_to_string(sig_path(&index)).map_err(|e| format!("signature file: {e}"))?;
            crypto::verify(&public_key, &bytes, &sig)
                .map_err(|_| "signature does NOT match".to_string())?;
            println!("signature OK");
            Ok(())
        }
        Cmd::Keygen { secret_out } => {
            if secret_out.exists() {
                return Err(format!(
                    "{} exists; refusing to overwrite a key",
                    secret_out.display()
                ));
            }
            let (sk, pk) = crypto::generate_keypair();
            if let Some(p) = secret_out.parent() {
                fs::create_dir_all(p).map_err(err)?;
            }
            fs::write(&secret_out, sk).map_err(err)?;
            println!("secret key written to {}", secret_out.display());
            println!("public key: {pk}");
            Ok(())
        }
        Cmd::Draft {
            repo,
            tag,
            zip,
            url,
            asset,
            out,
        } => draft(
            &repo,
            tag.as_deref(),
            zip.as_deref(),
            url,
            asset.as_deref(),
            out.as_deref(),
        ),
        Cmd::Scout {
            registry,
            since,
            repo,
            json,
        } => scout(&registry, since.as_deref(), &repo, json.as_deref()),
        Cmd::Watch {
            registry,
            diff,
            mark_gone,
        } => match diff {
            Some(z) => {
                let d = listing_diff(&z[0], &z[1])?;
                print!("{}", d.markdown());
                Ok(())
            }
            None => watch(&registry, mark_gone),
        },
    }
}

/// Image links in a README (markdown and <img>), made absolute.
fn readme_images(md: &str, home: &Repo, branch: &str) -> Vec<String> {
    let mut found: Vec<String> = vec![];
    let bytes = md.as_bytes();
    let mut push = |raw: &str| {
        let u = raw.trim().trim_matches(|c| c == '<' || c == '>');
        let u = u.split_whitespace().next().unwrap_or_default();
        if u.is_empty() {
            return;
        }
        let abs = if u.starts_with("https://") {
            home.to_raw(u)
        } else if u.starts_with("http") || u.starts_with("data:") || u.starts_with('#') {
            return;
        } else {
            home.raw(branch, u)
        };
        if !found.contains(&abs) {
            found.push(abs);
        }
    };
    // ![alt](url)
    let mut i = 0;
    while let Some(p) = md[i..].find("](") {
        let start = i + p + 2;
        let is_img = md[..i + p]
            .rfind("![")
            .is_some_and(|b| !md[b..i + p].contains('\n'));
        if let Some(end) = md[start..].find(')') {
            if is_img {
                push(&md[start..start + end]);
            }
            i = start + end;
        } else {
            break;
        }
    }
    // <img src="url">
    let lower = md.to_lowercase();
    let mut j = 0;
    while let Some(p) = lower[j..].find("<img") {
        let tag_start = j + p;
        let tag_end = lower[tag_start..]
            .find('>')
            .map_or(md.len(), |e| tag_start + e);
        let tag = &md[tag_start..tag_end];
        if let Some(s) = tag.find("src=") {
            let rest = &tag[s + 4..];
            let q = rest.chars().next().unwrap_or('"');
            let val: String = rest[q.len_utf8()..]
                .chars()
                .take_while(|c| *c != q)
                .collect();
            push(&val);
        }
        j = tag_end.min(bytes.len());
        if j >= md.len() {
            break;
        }
    }
    found
        .into_iter()
        .filter(|u| {
            let l = u.to_lowercase();
            let path = l.split('?').next().unwrap_or_default();
            let picture = [".png", ".jpg", ".jpeg", ".webp", ".gif"]
                .iter()
                .any(|e| path.ends_with(e))
                || l.starts_with("https://user-images.githubusercontent.com/");
            let junk = [
                "badge", "shields", "logo", "icon", "banner", "avatar", "favicon", "button",
                "sponsor", "kofi", "ko-fi", "paypal", "discord",
            ]
            .iter()
            .any(|w| path.rsplit('/').next().unwrap_or_default().contains(w));
            picture
                && !junk
                && !u.contains("/releases/download/")
                && validate::IMAGE_HOSTS.iter().any(|h| u.starts_with(h))
        })
        .collect()
}

/// Pictures stored in the repository itself, for mods whose README shows none: one banner or
/// cover first, then screenshots. Icons, logos, fonts and the mod's own in-game files are skipped.
fn tree_images(files: &[(String, u64)], home: &Repo, branch: &str) -> Vec<String> {
    const SHOT: &[&str] = &[
        "screenshot",
        "screen",
        "shot",
        "preview",
        "gallery",
        "showcase",
        "demo",
        "menu",
        "ingame",
        "in-game",
    ];
    const BANNER: &[&str] = &["banner", "cover", "hero", "header", "social"];
    const SKIP: &[&str] = &[
        "icon",
        "logo",
        "emote",
        "avatar",
        "badge",
        "favicon",
        "button",
        "thumb",
        "glyph",
        "font",
        "sprite",
        "texture",
        "cursor",
        "char_",
        "pricedown",
        "sponsor",
        "kofi",
        "ko-fi",
        "paypal",
        "discord",
    ];
    // Folders a mod ships into the game; pictures there are its own assets, not screenshots.
    const GAME_DIRS: &[&str] = &[
        "data/",
        "mods/",
        "plugins/",
        "scripts/",
        "bin/",
        "src/",
        "examples/",
        "tools/",
        "fonts/",
        "icons/",
        "node_modules/",
    ];
    let (mut banners, mut shots) = (vec![], vec![]);
    for (path, size) in files {
        let l = path.to_lowercase();
        let name = l.rsplit('/').next().unwrap_or_default();
        let picture = [".png", ".jpg", ".jpeg", ".webp", ".gif"]
            .iter()
            .any(|e| name.ends_with(e));
        if !picture || !(4_000..8_000_000).contains(size) || SKIP.iter().any(|w| name.contains(w)) {
            continue;
        }
        if GAME_DIRS
            .iter()
            .any(|d| l.starts_with(d) || l.contains(&format!("/{d}")))
        {
            continue;
        }
        let url = home.raw(branch, &path.replace(' ', "%20"));
        if SHOT.iter().any(|w| name.contains(w)) || l.contains("screenshots/") {
            shots.push(url);
        } else if BANNER.iter().any(|w| name.contains(w)) {
            banners.push(url);
        }
    }
    banners.truncate(1);
    banners.extend(shots);
    banners
}

/// See `Cmd::Images`.
fn images_cmd(dir: &Path, only: Option<&str>, force: bool, max: usize) -> Res<()> {
    #[derive(Deserialize)]
    struct RepoInfo {
        default_branch: String,
    }
    let reg = load_registry(dir)?;
    let http = Net::new().map_err(err)?;
    for (path, m) in &reg.mods {
        if only.is_some_and(|o| o != m.id) || (!force && !m.images.is_empty()) {
            continue;
        }
        let Some(home) = Repo::parse(&m.homepage) else {
            continue;
        };
        let info: RepoInfo = match gh_json(&http, &home.api("")) {
            Ok(r) => r,
            Err(e) => {
                println!("{}: {e}", m.id);
                continue;
            }
        };
        let (readme, accept) = home.readme_api();
        let md = match gh_get(&http, &readme, Some(accept)) {
            Ok(b) => String::from_utf8_lossy(&b).to_string(),
            Err(_) => String::new(),
        };
        let mut imgs = readme_images(&md, &home, &info.default_branch);
        if imgs.is_empty() {
            #[derive(Deserialize)]
            struct Tree {
                tree: Vec<Node>,
            }
            #[derive(Deserialize)]
            struct Node {
                path: String,
                #[serde(default)]
                size: u64,
            }
            let url = home.api(&format!("/git/trees/{}?recursive=1", info.default_branch));
            if let Ok(t) = gh_json::<Tree>(&http, &url) {
                let files: Vec<(String, u64)> =
                    t.tree.into_iter().map(|n| (n.path, n.size)).collect();
                imgs = tree_images(&files, &home, &info.default_branch);
            }
        }
        // Only links that answer with an image.
        imgs.retain(|u| {
            http.get(u, &[], None)
                .is_ok_and(|f| matches!(f, Fetched::Body { ref bytes, .. } if bytes.len() > 2000))
        });
        imgs.truncate(max);
        if imgs.is_empty() {
            println!("{}: no screenshots", m.id);
            continue;
        }
        let mut e = m.clone();
        e.images = imgs;
        fs::write(path, serde_json::to_string_pretty(&e).map_err(err)? + "\n").map_err(err)?;
        println!("{}: {} image(s)", m.id, e.images.len());
    }
    Ok(())
}

/// A release tag split into its prefix and version: "v1.2" -> ("", "1.2"),
/// "wanted-manager-v1.0.1" -> ("wanted-manager", "1.0.1"). Repos that hold several mods give
/// each one its own prefix; the prefix is lowercased and loses its trailing "v", "-" and "_".
fn split_tag(tag: &str) -> (String, String) {
    let at = tag.find(|c: char| c.is_ascii_digit()).unwrap_or(tag.len());
    let prefix = tag[..at]
        .to_lowercase()
        .trim_end_matches(['v', 'V'])
        .trim_end_matches(['-', '_', '.', ' '])
        .to_string();
    (prefix, tag[at..].to_string())
}

/// The tag a release download belongs to, from its URL.
fn tag_of(url: &str) -> Option<String> {
    if let Some(rest) = url.split("/releases/download/").nth(1) {
        return rest.split('/').next().map(str::to_string);
    }
    url.split("/archive/refs/tags/")
        .nth(1)
        .map(|t| t.trim_end_matches(".zip").to_string())
}

/// Files for reading or building, not for the game: no reason to warn when no rule places them.
fn is_side_file(path: &str) -> bool {
    let lower = path.to_lowercase();
    let mut parts: Vec<&str> = lower.split('/').collect();
    let name = parts.pop().unwrap_or_default();
    const DIRS: [&str; 12] = [
        "source", "src", "sdk", "doc", "docs", "licenses", "licences", "license", "tests", "tools",
        "examples", "include",
    ];
    const EXTS: [&str; 21] = [
        "md", "pdf", "html", "pdb", "lib", "sha256", "sig", "bat", "cmd", "ps1", "sh", "c", "cc",
        "cpp", "h", "hpp", "inc", "rs", "cs", "py", "lock",
    ];
    parts.iter().any(|d| d.starts_with('.') || DIRS.contains(d))
        || name.starts_with('.')
        || [
            "license",
            "licence",
            "notice",
            "readme",
            "changelog",
            "credits",
            "sha256sums",
        ]
        .iter()
        .any(|w| name.contains(w))
        || name
            .rsplit_once('.')
            .is_some_and(|(_, e)| EXTS.contains(&e))
}

/// Files in a new release that no install rule places and that the release before it did not have:
/// the mod may need them (new voices, a new data folder), so a curator has to look. Both lists are
/// the paths left over after the rules; `swap` writes the old version's paths with the new version.
fn new_leftovers(old: &[String], new: &[String], swap: impl Fn(&str) -> String) -> Vec<String> {
    let known: BTreeSet<String> = old.iter().map(|p| swap(p).to_lowercase()).collect();
    new.iter()
        .filter(|p| !is_side_file(p) && !known.contains(&p.to_lowercase()))
        .cloned()
        .collect()
}

/// The archive's files that the version's rules do not place.
fn leftovers(v: &ModVersion, file: &Path) -> Res<Vec<String>> {
    let entries = archive::list_any(file, &v.asset.url).map_err(err)?;
    let placed: BTreeSet<String> = rules::plan(&v.install, &entries)
        .map_err(err)?
        .into_iter()
        .map(|p| p.from)
        .collect();
    Ok(entries
        .into_iter()
        .map(|e| e.path)
        .filter(|p| !placed.contains(p))
        .collect())
}

/// "taxi_us/ (125 files), voices.txt": whole folders, so a report stays short.
fn by_folder(files: &[String]) -> String {
    let mut dirs: BTreeMap<&str, Vec<&str>> = BTreeMap::new();
    for f in files {
        dirs.entry(f.rsplit_once('/').map_or("", |(d, _)| d))
            .or_default()
            .push(f);
    }
    let mut out: Vec<String> = vec![];
    for (dir, fs) in &dirs {
        if dir.is_empty() || fs.len() == 1 {
            out.extend(fs.iter().map(|f| f.to_string()));
        } else {
            out.push(format!("{dir}/ ({} files)", fs.len()));
        }
    }
    let more = out.len().saturating_sub(6);
    out.truncate(6);
    if more > 0 {
        out.push(format!("and {more} more"));
    }
    out.join(", ")
}

/// Whether pre-releases count as new versions of a mod: yes when the listed version is one itself.
/// Many authors mark every release as a pre-release without saying so in the version ("1.2.0"), so
/// GitHub's own mark counts too. A mod listed with a stable release only gets stable ones.
fn takes_prereleases(base: &ModVersion, releases: &[GhRelease]) -> bool {
    base.version.contains('-')
        || tag_of(&base.asset.url)
            .is_some_and(|t| releases.iter().any(|r| r.prerelease && r.tag_name == t))
}

/// See `Cmd::Versions`.
fn versions_cmd(dir: &Path, only: Option<&str>, max: usize) -> Res<()> {
    let reg = load_registry(dir)?;
    let http = Net::new().map_err(err)?;
    let tmp = std::env::temp_dir().join(format!("gtavista-versions-{}", std::process::id()));
    fs::create_dir_all(&tmp).map_err(err)?;
    let strip = |t: &str| t.trim_start_matches(['v', 'V']).to_string();
    let no_digits = |s: &str| {
        s.chars()
            .filter(|c| !c.is_ascii_digit())
            .collect::<String>()
    };
    for (path, m) in &reg.mods {
        if only.is_some_and(|o| o != m.id) {
            continue;
        }
        let Some(home) = Repo::parse(&m.homepage) else {
            continue;
        };
        let (owner, repo) = (&home.owner, &home.name);
        let Some(base) = m.latest().cloned() else {
            continue;
        };
        let releases: Vec<GhRelease> = match gh_json(&http, &home.api("/releases?per_page=30")) {
            Ok(r) => r,
            Err(e) => {
                println!("{}: {e}", m.id);
                continue;
            }
        };
        // A repository that moved (renamed or handed to an organisation): GitHub redirects, but its
        // downloads now live under another name than the homepage. A curator updates the entry.
        let site = format!("{}/", home.host);
        let own = format!("{}/{}/{}/", home.host, owner, repo).to_lowercase();
        if let Some(moved) = releases
            .iter()
            .flat_map(|r| r.assets.iter())
            .map(|a| a.browser_download_url.to_lowercase())
            .find(|u| u.contains(&site) && !u.contains(&own))
        {
            let to = moved
                .split(&site)
                .nth(1)
                .map(|r| r.split('/').take(2).collect::<Vec<_>>().join("/"))
                .unwrap_or_default();
            println!(
                "{}: new release needs a curator (the repository moved to {to}; update the homepage)",
                m.id
            );
            continue;
        }
        let base_pre = takes_prereleases(&base, &releases);
        let base_name = base
            .asset
            .url
            .rsplit('/')
            .next()
            .unwrap_or_default()
            .to_string();
        let tag_zip = base.asset.url.contains("/archive/refs/tags/");
        // Only releases of this mod: in a repo with several mods, their tags carry other prefixes.
        let base_prefix = tag_of(&base.asset.url)
            .map(|t| split_tag(&t).0)
            .unwrap_or_default();
        let bare_versions = !base_prefix.is_empty()
            && tag_of(&base.asset.url).is_some_and(|t| split_tag(&t).1 == strip(&base.version));
        let mut entry = m.clone();
        let mut added = vec![];
        let mut seen_newer = false;
        for rel in releases
            .iter()
            .filter(|r| !r.draft && (base_pre || !r.prerelease))
            .filter(|r| split_tag(&r.tag_name).0 == base_prefix)
        {
            // Written the way the entry writes its versions: "build-3.1" stays whole, but a mod
            // listed as "1.0.1" from the tag "wanted-manager-v1.0.1" gets "1.0.2", not the tag.
            let ver = if bare_versions {
                split_tag(&rel.tag_name).1
            } else {
                strip(&rel.tag_name)
            };
            // Newer releases are always tried; older ones only until the entry has `max` versions.
            let newer = aviary_core::model::compare_versions(&ver, &strip(&base.version))
                == std::cmp::Ordering::Greater;
            if !newer && entry.versions.len() >= max {
                continue;
            }
            // Of the releases newer than the entry, only the newest one: no steps in between.
            if newer {
                if seen_newer {
                    continue;
                }
                seen_newer = true;
            }
            if entry.versions.iter().any(|v| strip(&v.version) == ver) {
                continue;
            }
            // The same download under this release's version.
            let (url, size_hint) = if tag_zip {
                (
                    format!(
                        "https://github.com/{owner}/{repo}/archive/refs/tags/{}.zip",
                        rel.tag_name
                    ),
                    0,
                )
            } else {
                let want = base_name.replace(&base.version, &ver);
                let a = rel.assets.iter().find(|a| a.name == want).or_else(|| {
                    rel.assets
                        .iter()
                        .find(|a| no_digits(&a.name) == no_digits(&base_name))
                });
                match a {
                    Some(a) => (a.browser_download_url.clone(), a.size),
                    None => {
                        if newer {
                            println!(
                                "{} {ver}: new release needs a curator (no download with the same name)",
                                m.id
                            );
                        }
                        continue;
                    }
                }
            };
            let file = tmp.join(format!("{}-{ver}", m.id));
            let get = || http.download(&url, &[], &file, archive::MAX_ARCHIVE_BYTES, &|_, _| {});
            if let Err(e) = get().or_else(|_| get()) {
                // Never silent: a missed release would otherwise look like no release.
                let what = if newer {
                    "new release needs a curator"
                } else {
                    "skipped"
                };
                println!("{} {ver}: {what} (the download failed twice: {e})", m.id);
                continue;
            }
            let swap = |s: &str| s.replace(&base.version, &ver);
            let mut v = base.clone();
            v.version = ver.clone();
            v.released = rel
                .published_at
                .clone()
                .unwrap_or_default()
                .chars()
                .take(10)
                .collect();
            v.asset = Asset {
                url: url.clone(),
                sha256: crypto::sha256_file(&file).map_err(err)?,
                size: fs::metadata(&file).map_err(err)?.len().max(size_hint),
            };
            v.builds = base
                .builds
                .keys()
                .map(|b| (b.clone(), aviary_core::model::BuildStatus::Untested))
                .collect();
            v.install.iter_mut().for_each(|r| r.from = swap(&r.from));
            v.launch.iter_mut().for_each(|l| l.from = swap(&l.from));
            if let Some(i) = v.installer.as_mut() {
                i.file = swap(&i.file);
            }
            v.reviewed = None;
            v.available = true;
            v.changelog =
                rel.body.as_ref().filter(|b| !b.trim().is_empty()).map(|b| {
                    Text::from([("en".to_string(), b.chars().take(700).collect::<String>())])
                });
            let mut probe = entry.clone();
            probe.versions.push(v.clone());
            let problems = validate::check_asset(&probe, &ver, &file);
            // The rules were copied from the version before: say so when they skip something new.
            if problems.is_empty() && newer && v.installer.is_none() {
                let old = tmp.join(format!("{}-{}-old", m.id, base.version));
                let skipped = http
                    .download(
                        &base.asset.url,
                        &[],
                        &old,
                        archive::MAX_ARCHIVE_BYTES,
                        &|_, _| {},
                    )
                    .map_err(err)
                    .and_then(|_| leftovers(&base, &old))
                    .and_then(|o| Ok(new_leftovers(&o, &leftovers(&v, &file)?, swap)));
                let _ = fs::remove_file(&old);
                match skipped {
                    Ok(f) if f.is_empty() => {}
                    Ok(f) => println!(
                        "{} {ver}: new files are not placed: {}",
                        m.id,
                        by_folder(&f)
                    ),
                    Err(e) => println!(
                        "{} {ver}: new files are not checked: no comparison with {} ({e})",
                        m.id, base.version
                    ),
                }
            }
            let _ = fs::remove_file(&file);
            if problems.is_empty() {
                entry.versions.push(v);
                added.push(ver);
            } else {
                if newer {
                    println!(
                        "{} {ver}: new release needs a curator ({})",
                        m.id,
                        problems.join("; ")
                    );
                } else {
                    println!("{} {ver}: skipped ({})", m.id, problems.join("; "));
                }
            }
        }
        if !added.is_empty() {
            fs::write(
                path,
                serde_json::to_string_pretty(&entry).map_err(err)? + "\n",
            )
            .map_err(err)?;
            println!("{}: added {}", m.id, added.join(", "));
        }
    }
    let _ = fs::remove_dir_all(&tmp);
    Ok(())
}

fn sig_path(index: &Path) -> PathBuf {
    let mut s = index.as_os_str().to_owned();
    s.push(".sig");
    PathBuf::from(s)
}

// ----- loading -----------------------------------------------------------------------------------

struct Registry {
    builds: BuildsFile,
    mods: Vec<(PathBuf, ModEntry)>,
    problems: BTreeMap<String, Vec<String>>,
}

fn load_registry(dir: &Path) -> Res<Registry> {
    let builds_path = dir.join("builds.json");
    let builds: BuildsFile = serde_json::from_slice(
        &fs::read(&builds_path).map_err(|e| format!("{}: {e}", builds_path.display()))?,
    )
    .map_err(|e| format!("builds.json: {e}"))?;
    let mut problems = BTreeMap::new();
    let bp = validate::check_builds(&builds);
    if !bp.is_empty() {
        problems.insert("builds.json".to_string(), bp);
    }
    let mut mods = vec![];
    let mods_dir = dir.join("mods");
    let mut files: Vec<PathBuf> = fs::read_dir(&mods_dir)
        .map(|rd| {
            rd.flatten()
                .map(|e| e.path())
                .filter(|p| p.extension().is_some_and(|x| x == "json"))
                .collect()
        })
        .unwrap_or_default();
    files.sort();
    for f in files {
        let name = format!(
            "mods/{}",
            f.file_name().unwrap_or_default().to_string_lossy()
        );
        match fs::read(&f)
            .map_err(err)
            .and_then(|b| serde_json::from_slice::<ModEntry>(&b).map_err(err))
        {
            Ok(m) => mods.push((f, m)),
            Err(e) => {
                problems.insert(name, vec![format!("not valid JSON for a mod entry: {e}")]);
            }
        }
    }
    Ok(Registry {
        builds,
        mods,
        problems,
    })
}

fn validate_cmd(dir: &Path, download: bool, only: &[PathBuf], community: bool) -> Res<()> {
    let mut reg = load_registry(dir)?;
    let known: Vec<String> = reg.builds.builds.iter().map(|b| b.id.clone()).collect();
    let mut ids = BTreeSet::new();
    let http = Net::new().map_err(err)?;
    let tmp = std::env::temp_dir().join(format!("gtavista-validate-{}", std::process::id()));
    for (path, m) in &reg.mods {
        let selected = only.is_empty()
            || only
                .iter()
                .any(|o| path.ends_with(o) || o.ends_with(path.file_name().unwrap_or_default()));
        let name = format!(
            "mods/{}",
            path.file_name().unwrap_or_default().to_string_lossy()
        );
        let mut p = validate::check_entry(m, &known, path.file_stem().and_then(|s| s.to_str()));
        if !ids.insert(m.id.clone()) {
            p.push(format!("id '{}' is used by two files", m.id));
        }
        if community && selected {
            p.extend(validate::check_community(m));
        }
        for r in &m.requires {
            if !reg.mods.iter().any(|(_, o)| o.id == r.id) {
                p.push(format!("requires '{}', which is not in the registry", r.id));
            }
        }
        if download && selected && p.is_empty() {
            for v in m.versions.iter().filter(|v| v.available) {
                let zip = tmp.join(format!("{}-{}.zip", m.id, v.version));
                match http.download(
                    &v.asset.url,
                    &[],
                    &zip,
                    archive::MAX_ARCHIVE_BYTES,
                    &|_, _| {},
                ) {
                    Ok(()) => p.extend(validate::check_asset(m, &v.version, &zip)),
                    Err(e) => p.push(format!("version {}: download failed: {e}", v.version)),
                }
                let _ = fs::remove_file(&zip);
            }
        }
        if !p.is_empty() {
            reg.problems.entry(name).or_default().extend(p);
        }
    }
    let _ = fs::remove_dir_all(&tmp);
    if reg.problems.is_empty() {
        println!("OK: builds.json and {} mod(s) are valid", reg.mods.len());
        Ok(())
    } else {
        for (file, ps) in &reg.problems {
            println!("{file}:");
            for p in ps {
                println!("  - {p}");
            }
        }
        Err(format!("{} file(s) have problems", reg.problems.len()))
    }
}

fn build_index(dir: &Path, out: &Path, stats: bool) -> Res<()> {
    let reg = load_registry(dir)?;
    if !reg.problems.is_empty() {
        return Err("the registry has problems; run validate".into());
    }
    let http = Net::new().map_err(err)?;
    let mut mods: Vec<ModEntry> = reg.mods.into_iter().map(|(_, m)| m).collect();
    // A mod with no downloadable version left (its repo is gone) is not offered any more. Players
    // who have it keep it: the app manages installed mods from its own records.
    mods.retain(|m| {
        let keep = m.versions.iter().any(|v| v.available);
        if !keep {
            println!("{}: left out, no version available", m.id);
        }
        keep
    });
    if stats {
        for m in mods.iter_mut() {
            if let Some(home) = Repo::parse(&m.homepage) {
                if let Ok(repo) = gh_json::<serde_json::Value>(&http, &home.api("")) {
                    m.repo_created = repo["created_at"].as_str().map(str::to_string);
                    // Gitea calls them stars_count.
                    m.stars = repo["stargazers_count"]
                        .as_u64()
                        .or_else(|| repo["stars_count"].as_u64());
                    m.forks = repo["forks_count"].as_u64();
                }
                if let Ok(rels) =
                    gh_json::<Vec<GhRelease>>(&http, &home.api("/releases?per_page=100"))
                {
                    m.downloads = Some(
                        rels.iter()
                            .flat_map(|r| r.assets.iter())
                            .map(|a| a.download_count)
                            .sum(),
                    );
                }
            }
        }
    }
    mods.sort_by(|a, b| a.id.cmp(&b.id));
    let index = Index {
        schema: SCHEMA,
        generated: chrono::Utc::now().format("%Y-%m-%dT%H:%M:%SZ").to_string(),
        builds: reg.builds.builds,
        framework_rules: reg.builds.framework_rules,
        mods,
    };
    fs::create_dir_all(out).map_err(err)?;
    let path = out.join("index.json");
    fs::write(&path, serde_json::to_vec_pretty(&index).map_err(err)?).map_err(err)?;
    println!("wrote {} with {} mod(s)", path.display(), index.mods.len());
    Ok(())
}

// ----- GitHub helpers ----------------------------------------------------------------------------

fn gh_headers() -> Vec<(String, String)> {
    let mut h = vec![
        (
            "Accept".to_string(),
            "application/vnd.github+json".to_string(),
        ),
        ("X-GitHub-Api-Version".to_string(), "2022-11-28".to_string()),
    ];
    if let Ok(t) = std::env::var("GITHUB_TOKEN")
        && !t.trim().is_empty()
    {
        h.push(("Authorization".to_string(), format!("Bearer {}", t.trim())));
    }
    h
}

fn gh_get(http: &dyn Http, url: &str, accept: Option<&str>) -> Res<Vec<u8>> {
    // GitHub's headers and token only go to GitHub.
    let mut owned = if url.starts_with("https://api.github.com/") {
        gh_headers()
    } else {
        vec![("Accept".to_string(), "application/json".to_string())]
    };
    if let Some(a) = accept {
        owned.retain(|(k, _)| k != "Accept");
        owned.push(("Accept".into(), a.into()));
    }
    let headers: Vec<(&str, &str)> = owned
        .iter()
        .map(|(k, v)| (k.as_str(), v.as_str()))
        .collect();
    match http.get(url, &headers, None).map_err(err)? {
        Fetched::Body { bytes, .. } => Ok(bytes),
        Fetched::NotModified => Err("unexpected 304".into()),
    }
}

fn gh_json<T: for<'de> Deserialize<'de>>(http: &dyn Http, url: &str) -> Res<T> {
    serde_json::from_slice(&gh_get(http, url, None)?).map_err(|e| format!("{url}: {e}"))
}

/// A project link (GitHub or a trusted Gitea host), or `owner/repo` for GitHub.
fn parse_repo(s: &str) -> Res<Repo> {
    let s = s.trim().trim_end_matches('/');
    if let Some(x) = Repo::parse(s) {
        return Ok(x);
    }
    let mut it = s.split('/');
    match (it.next(), it.next(), it.next()) {
        (Some(o), Some(r), None) if !o.is_empty() && !r.is_empty() => Ok(Repo {
            host: "github.com".into(),
            owner: o.into(),
            name: r.into(),
        }),
        _ => Err(format!("'{s}' is not owner/repo or a project link")),
    }
}

// ----- draft ----------------------------------------------------------------------------------------

fn draft(
    repo: &str,
    tag: Option<&str>,
    zip: Option<&Path>,
    url: Option<String>,
    asset_pref: Option<&str>,
    out: Option<&Path>,
) -> Res<()> {
    let home = parse_repo(repo)?;
    let (owner, name) = (home.owner.clone(), home.name.clone());
    let http = Net::new().map_err(err)?;
    let tmp = std::env::temp_dir().join(format!("gtavista-draft-{}.zip", std::process::id()));
    let (zip_path, asset_url, version, released, notes, description, license) = match zip {
        Some(z) => (
            z.to_path_buf(),
            url.ok_or("--zip needs --url with the release download link")?,
            tag.unwrap_or("0.0.0").to_string(),
            chrono::Utc::now().format("%Y-%m-%d").to_string(),
            String::new(),
            String::new(),
            String::new(),
        ),
        None => {
            let rel: GhRelease = match tag {
                Some(t) => gh_json(&http, &home.api(&format!("/releases/tags/{t}")))?,
                None => gh_json(&http, &home.api("/releases/latest"))?,
            };
            // An exact asset name (e.g. a single dxgi.dll or an installer .exe) wins over the zip guess.
            let exact =
                asset_pref.and_then(|p| rel.assets.iter().find(|a| a.name.eq_ignore_ascii_case(p)));
            let a = exact
                .or_else(|| pick_asset(&rel.assets, asset_pref))
                .ok_or("the release has no .zip file (name a single file with --asset)")?;
            http.download(
                &a.browser_download_url,
                &[],
                &tmp,
                archive::MAX_ARCHIVE_BYTES,
                &|_, _| {},
            )
            .map_err(err)?;
            let repo_json: serde_json::Value = gh_json(&http, &home.api(""))?;
            (
                tmp.clone(),
                a.browser_download_url.clone(),
                rel.tag_name.trim_start_matches('v').to_string(),
                rel.published_at
                    .unwrap_or_default()
                    .chars()
                    .take(10)
                    .collect(),
                rel.body.unwrap_or_default(),
                repo_json["description"]
                    .as_str()
                    .unwrap_or_default()
                    .to_string(),
                repo_json["license"]["spdx_id"]
                    .as_str()
                    .unwrap_or_default()
                    .to_string(),
            )
        }
    };
    let entries = archive::list_any(&zip_path, &asset_url).map_err(err)?;
    let g = guess(&entries);
    let sha = crypto::sha256_file(&zip_path).map_err(err)?;
    let size = fs::metadata(&zip_path).map_err(err)?.len();
    let id: String = name
        .to_lowercase()
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() { c } else { '-' })
        .collect();
    let id = id.trim_matches('-').to_string();
    let is_framework = entries.iter().any(|e| {
        let n = e.path.to_lowercase();
        n.ends_with("vise_core.dll") || n.ends_with("vicehook.dll")
    });
    let mut summary = Text::new();
    summary.insert(
        "en".into(),
        if description.is_empty() {
            "TODO: one plain sentence about what the mod does.".into()
        } else {
            description
        },
    );
    summary.insert(
        "nl".into(),
        "TODO: één eenvoudige zin over wat de mod doet.".into(),
    );
    let mut how = Text::new();
    how.insert("en".into(), "TODO: e.g. In the game, press F4.".into());
    how.insert("nl".into(), "TODO: bv. Druk in het spel op F4.".into());
    let entry = ModEntry {
        schema: SCHEMA,
        id,
        name: name.clone(),
        author: owner.clone(),
        homepage: home.web(),
        license,
        kind: if is_framework {
            ModKind::Framework
        } else {
            ModKind::Mod
        },
        category: vec![],
        summary,
        description: Text::new(),
        how_to_use: how,
        images: vec![],
        claims: aviary_core::model::Claims {
            files: g.claims.clone(),
            hotkeys: vec![],
        },
        requires: vec![],
        conflicts: vec![],
        versions: vec![ModVersion {
            identity: None,
            version,
            released,
            asset: Asset {
                url: asset_url,
                sha256: sha,
                size,
            },
            builds: BTreeMap::new(),
            install: g.rules.clone(),
            keep_on_update: vec![],
            launch: vec![],
            installer: None,
            ini: vec![],
            extras: vec![],
            reviewed: None,
            changelog: (!notes.trim().is_empty())
                .then(|| Text::from([("en".to_string(), notes.chars().take(2000).collect())])),
            provides: vec![],
            available: true,
        }],
        downloads: None,
        repo_created: None,
        stars: None,
        forks: None,
        external_stats: None,
    };
    let _ = fs::remove_file(&tmp);
    let json = serde_json::to_string_pretty(&entry).map_err(err)?;
    match out {
        Some(o) => {
            // A folder (e.g. mods/) gets <id>.json inside it.
            let o = if o.is_dir() {
                o.join(format!("{}.json", entry.id))
            } else {
                o.to_path_buf()
            };
            fs::write(&o, format!("{json}\n")).map_err(err)?;
            eprintln!("wrote {}", o.display());
        }
        None => println!("{json}"),
    }
    eprintln!("\nFiles in the zip:");
    for e in &entries {
        eprintln!("  {} ({} bytes)", e.path, e.size);
    }
    eprintln!("\nGuessed placement (check it!):");
    for r in &g.rules {
        eprintln!("  {} -> {}", r.from, r.to);
    }
    for n in &g.notes {
        eprintln!("  note: {n}");
    }
    Ok(())
}

// ----- scout --------------------------------------------------------------------------------------

const DEFAULT_QUERIES: [&str; 8] = [
    "\"GTA VI\" mod",
    "\"GTA VI\" larp",
    "VISE plugin",
    "ViceHook",
    "\"GTA VI\" asi",
    "larp mod",
    "vodka mod gta",
    "\"GTA VI\" story mode",
];

#[derive(Debug, Serialize)]
struct Candidate {
    repo: String,
    url: String,
    created: String,
    pushed: String,
    stars: u64,
    has_zip_release: bool,
    license: String,
    flags: Vec<String>,
    score: i32,
    description: String,
}

#[derive(Deserialize)]
struct SearchResult {
    items: Vec<serde_json::Value>,
}

fn readme_flags(readme: &str) -> Vec<String> {
    let l = readme.to_lowercase();
    let mut f = vec![];
    let password = [
        "password",
        "passwort",
        "mot de passe",
        "contraseña",
        "senha",
        "pass:",
        "pw:",
        "пароль",
    ];
    if password.iter().any(|p| l.contains(p)) {
        f.push("README mentions a password".into());
    }
    let hosts = [
        "mega.nz",
        "mediafire.com",
        "drive.google.com",
        "dropbox.com",
        "gofile.io",
        "anonfiles",
        "pixeldrain",
        "bit.ly/",
        "tinyurl.com",
        "cdn.discordapp.com",
        "t.me/",
        "sendspace",
        "workupload",
        "linkvertise",
        "direct-link.net",
    ];
    for h in hosts {
        if l.contains(h) {
            f.push(format!("download link outside the project ({h})"));
        }
    }
    f
}

/// Recently updated projects on a Gitea host, newest first, back to `since` (at most 300).
/// Read-only copies of GitHub repositories and projects without releases are left out.
fn gitea_recent(
    http: &dyn Http,
    host: &str,
    since: Option<&str>,
) -> Vec<(Repo, serde_json::Value)> {
    #[derive(Deserialize)]
    struct Page {
        data: Vec<serde_json::Value>,
    }
    let mut out = vec![];
    'pages: for page in 1..=6 {
        let url = format!(
            "https://{host}/api/v1/repos/search?sort=updated&order=desc&limit=50&page={page}"
        );
        let items = match gh_json::<Page>(http, &url) {
            Ok(p) => p.data,
            Err(e) => {
                eprintln!("{host}: {e}");
                break;
            }
        };
        if items.is_empty() {
            break;
        }
        for item in items {
            let updated = item["updated_at"].as_str().unwrap_or_default();
            if since.is_some_and(|d| updated < d) {
                break 'pages;
            }
            let owner = item["owner"]["login"].as_str().unwrap_or_default();
            let desc = item["description"].as_str().unwrap_or_default();
            if item["mirror"].as_bool() == Some(true)
                || item["fork"].as_bool() == Some(true)
                || owner == "github"
                || owner == "gtahub"
                || desc.starts_with("Read-only copy of")
                || desc.starts_with("Frozen read-only copy")
                || item["release_counter"].as_u64() == Some(0)
            {
                continue;
            }
            if let Some(home) = item["html_url"].as_str().and_then(Repo::parse) {
                out.push((home, item));
            }
        }
    }
    out
}

fn days_since(date: &str) -> i64 {
    chrono::DateTime::parse_from_rfc3339(date)
        .map(|d| (chrono::Utc::now() - d.with_timezone(&chrono::Utc)).num_days())
        .unwrap_or(9999)
}

fn scout(
    registry: &Path,
    since: Option<&str>,
    extra: &[String],
    json_out: Option<&Path>,
) -> Res<()> {
    let http = Net::new().map_err(err)?;
    let listed: BTreeSet<String> = load_registry(registry)
        .map(|r| {
            r.mods
                .iter()
                .filter_map(|(_, m)| Repo::parse(&m.homepage))
                .map(|r| r.label().to_lowercase())
                .collect()
        })
        .unwrap_or_default();
    let deny: BTreeSet<String> = fs::read(registry.join("denylist.json"))
        .ok()
        .and_then(|b| serde_json::from_slice::<Vec<serde_json::Value>>(&b).ok())
        .map(|v| {
            v.iter()
                .filter_map(|x| x["repo"].as_str().map(|s| s.to_lowercase()))
                .collect()
        })
        .unwrap_or_default();
    let queries: Vec<String> = fs::read_to_string(registry.join("scout/queries.txt"))
        .map(|s| {
            s.lines()
                .map(str::trim)
                .filter(|l| !l.is_empty() && !l.starts_with('#'))
                .map(str::to_string)
                .collect()
        })
        .unwrap_or_else(|_| DEFAULT_QUERIES.iter().map(|s| s.to_string()).collect());

    // Keyed by Repo::label(): owner/repo on GitHub, host/owner/repo elsewhere.
    let mut repos: BTreeMap<String, (Repo, serde_json::Value)> = BTreeMap::new();
    for q in &queries {
        let mut query = q.clone();
        if let Some(d) = since {
            query.push_str(&format!(" pushed:>={d}"));
        }
        let url = format!(
            "https://api.github.com/search/repositories?q={}&sort=updated&per_page=50",
            query
                .replace(' ', "+")
                .replace('"', "%22")
                .replace('>', "%3E")
                .replace('=', "%3D")
        );
        match gh_json::<SearchResult>(&http, &url) {
            Ok(r) => {
                for item in r.items {
                    if let Some(home) = item["html_url"].as_str().and_then(Repo::parse) {
                        repos.entry(home.label()).or_insert((home, item));
                    }
                }
            }
            Err(e) => eprintln!("search '{q}' failed: {e}"),
        }
    }
    for host in forge::GITEA_HOSTS {
        for (home, item) in gitea_recent(&http, host, since) {
            repos.entry(home.label()).or_insert((home, item));
        }
    }
    for e in extra {
        let home = parse_repo(e)?;
        if let Ok(v) = gh_json::<serde_json::Value>(&http, &home.api("")) {
            repos.insert(home.label(), (home, v));
        }
    }

    let ps5 = ["ppsa38500", "jailbreak", "payload", ".elf", "ps5"];
    let not_mods = [
        "save editor",
        "launcher",
        "runner",
        "emulator",
        "port",
        "recompil",
        "decompil",
    ];
    let mut readme_hashes: BTreeMap<String, Vec<String>> = BTreeMap::new();
    let mut out = vec![];
    for (full, (home, item)) in &repos {
        let lower = full.to_lowercase();
        if listed.contains(&lower) || deny.contains(&lower) {
            continue;
        }
        let desc = item["description"].as_str().unwrap_or_default().to_string();
        let dl = desc.to_lowercase();
        if ps5.iter().any(|k| dl.contains(k) || lower.contains(k)) {
            continue;
        }
        if not_mods.iter().any(|k| dl.contains(k)) && !dl.contains("mod") {
            continue;
        }
        // Gitea: stars_count and updated_at.
        let stars = item["stargazers_count"]
            .as_u64()
            .or_else(|| item["stars_count"].as_u64())
            .unwrap_or(0);
        let created = item["created_at"].as_str().unwrap_or_default().to_string();
        let pushed = item["pushed_at"]
            .as_str()
            .or_else(|| item["updated_at"].as_str())
            .unwrap_or_default()
            .to_string();
        let mut flags = vec![];
        let age = days_since(&created);
        if stars >= 50 && age < 3 {
            flags.push(format!("{stars} stars on a repo {age} day(s) old"));
        }
        // README via the API, as text. Never any release file.
        let (readme_url, accept) = home.readme_api();
        let readme = gh_get(&http, &readme_url, Some(accept))
            .map(|b| String::from_utf8_lossy(&b).to_string())
            .unwrap_or_default();
        flags.extend(readme_flags(&readme));
        if readme.len() > 200 {
            readme_hashes
                .entry(crypto::sha256_bytes(readme.trim().as_bytes()))
                .or_default()
                .push(full.clone());
        }
        let releases: Vec<GhRelease> =
            gh_json(&http, &home.api("/releases?per_page=5")).unwrap_or_default();
        let assets: Vec<&str> = releases
            .iter()
            .flat_map(|r| r.assets.iter().map(|a| a.name.as_str()))
            .collect();
        let has_zip = assets.iter().any(|a| a.to_lowercase().ends_with(".zip"));
        // A set: the same installer is often attached to every release.
        let exe_assets: BTreeSet<&&str> = assets
            .iter()
            .filter(|a| {
                [".exe", ".scr", ".bat", ".msi"]
                    .iter()
                    .any(|x| a.to_lowercase().ends_with(x))
            })
            .collect();
        if !exe_assets.is_empty() {
            flags.push(format!(
                "release contains programs: {}",
                exe_assets
                    .iter()
                    .map(|s| **s)
                    .collect::<Vec<_>>()
                    .join(", ")
            ));
        }
        if assets.iter().any(|a| {
            let l = a.to_lowercase();
            l.ends_with(".rar") || l.ends_with(".7z")
        }) {
            flags.push("release uses .rar/.7z (often password archives)".into());
        }
        if stars >= 50
            && home.is_github()
            && let Some(owner) = item["owner"]["login"].as_str()
            && let Ok(u) = gh_json::<serde_json::Value>(
                &http,
                &format!("https://api.github.com/users/{owner}"),
            )
        {
            let followers = u["followers"].as_u64().unwrap_or(0);
            let acc_age = days_since(u["created_at"].as_str().unwrap_or_default());
            if followers == 0 || acc_age < 30 {
                flags.push(format!(
                    "owner has {followers} followers, account {acc_age} day(s) old"
                ));
            }
        }
        let license = item["license"]["spdx_id"]
            .as_str()
            .unwrap_or_default()
            .to_string();
        let mut score = 0;
        score += if has_zip { 3 } else { -3 };
        score += if license.is_empty() || license == "NOASSERTION" {
            -1
        } else {
            2
        };
        score += if readme.len() > 500 { 1 } else { 0 };
        score += if days_since(&pushed) < 7 { 1 } else { 0 };
        score -= 4 * flags.len() as i32;
        out.push(Candidate {
            repo: full.clone(),
            url: home.web(),
            created,
            pushed,
            stars,
            has_zip_release: has_zip,
            license,
            flags,
            score,
            description: desc,
        });
    }
    for group in readme_hashes.values().filter(|g| g.len() > 1) {
        for c in out.iter_mut().filter(|c| group.contains(&c.repo)) {
            c.flags
                .push(format!("same README as {} other repo(s)", group.len() - 1));
            c.score -= 4;
        }
    }
    out.sort_by(|a, b| b.score.cmp(&a.score).then(a.repo.cmp(&b.repo)));
    if let Some(p) = json_out {
        fs::write(p, serde_json::to_vec_pretty(&out).map_err(err)?).map_err(err)?;
    }
    println!("# Scout report {}\n", chrono::Utc::now().format("%Y-%m-%d"));
    println!(
        "Tick a box or comment `/draft owner/repo` to draft an entry; `/deny owner/repo <reason>` to deny.\n"
    );
    println!("| | Repo | Age (days) | Stars | Zip release | License | Score | Flags |");
    println!("|---|---|---|---|---|---|---|---|");
    for c in &out {
        println!(
            "| - [ ] | [{}]({}) | {} | {} | {} | {} | {} | {} |",
            c.repo,
            c.url,
            days_since(&c.created),
            c.stars,
            if c.has_zip_release { "yes" } else { "no" },
            if c.license.is_empty() {
                "-"
            } else {
                &c.license
            },
            c.score,
            if c.flags.is_empty() {
                "-".to_string()
            } else {
                c.flags.join("; ")
            }
        );
    }
    Ok(())
}

// ----- watch --------------------------------------------------------------------------------------

#[derive(Debug, Default)]
struct ListingDiff {
    added: Vec<String>,
    removed: Vec<String>,
    changed_size: Vec<String>,
}

impl ListingDiff {
    fn markdown(&self) -> String {
        let mut s = String::new();
        for (title, list) in [
            ("Added", &self.added),
            ("Removed", &self.removed),
            ("Size changed", &self.changed_size),
        ] {
            s.push_str(&format!("**{title}** ({})\n", list.len()));
            for f in list {
                s.push_str(&format!("- `{f}`\n"));
            }
            s.push('\n');
        }
        s
    }
}

fn listing_diff(old: &Path, new: &Path) -> Res<ListingDiff> {
    let a: BTreeMap<String, u64> = archive::list(old)
        .map_err(err)?
        .into_iter()
        .map(|e| (e.path, e.size))
        .collect();
    let b: BTreeMap<String, u64> = archive::list(new)
        .map_err(err)?
        .into_iter()
        .map(|e| (e.path, e.size))
        .collect();
    let mut d = ListingDiff::default();
    for (p, s) in &b {
        match a.get(p) {
            None => d.added.push(p.clone()),
            Some(old) if old != s => d.changed_size.push(format!("{p} ({old} -> {s} bytes)")),
            _ => {}
        }
    }
    for p in a.keys() {
        if !b.contains_key(p) {
            d.removed.push(p.clone());
        }
    }
    Ok(d)
}

/// A repository answer that means the mod can no longer be downloaded: deleted, made private
/// (both 404) or taken down (451).
fn repo_gone(e: &str) -> bool {
    e.contains("not found") || e.contains("HTTP 451")
}

fn watch(dir: &Path, mark_gone: bool) -> Res<()> {
    let reg = load_registry(dir)?;
    let http = Net::new().map_err(err)?;
    let mut found = 0;
    for (path, m) in &reg.mods {
        let Some(home) = Repo::parse(&m.homepage) else {
            continue;
        };
        if !m.versions.iter().any(|v| v.available) {
            continue; // already marked
        }
        match gh_get(&http, &home.api(""), None) {
            Ok(_) => {}
            Err(e) if repo_gone(&e) => {
                found += 1;
                if mark_gone {
                    let mut e = m.clone();
                    for v in e.versions.iter_mut() {
                        v.available = false;
                    }
                    fs::write(path, serde_json::to_string_pretty(&e).map_err(err)? + "\n")
                        .map_err(err)?;
                    println!("{}: repo gone, marked unavailable", m.id);
                } else {
                    println!("{}: repo gone (mark unavailable)", m.id);
                }
                continue;
            }
            Err(e) => {
                eprintln!("{}: {e}", m.id);
                continue;
            }
        }
        // Newest release, prereleases included (some mods only publish those).
        match gh_json::<Vec<GhRelease>>(&http, &home.api("/releases?per_page=1")) {
            Ok(rels) => {
                let Some(rel) = rels.into_iter().next() else {
                    continue;
                };
                let tag = rel.tag_name.trim_start_matches('v');
                if !m
                    .versions
                    .iter()
                    .any(|v| v.version.trim_start_matches('v') == tag)
                {
                    found += 1;
                    println!(
                        "{}: new release {} ({})",
                        m.id,
                        rel.tag_name,
                        rel.published_at.unwrap_or_default()
                    );
                }
            }
            Err(e) => eprintln!("{}: {e}", m.id),
        }
    }
    if found == 0 {
        println!("nothing new");
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn prereleases_count_when_the_listed_version_is_one() {
        let releases: Vec<GhRelease> = serde_json::from_value(serde_json::json!([
            {"tag_name": "v1.5.0", "prerelease": true, "draft": false, "assets": []},
            {"tag_name": "v1.2.0", "prerelease": true, "draft": false, "assets": []},
            {"tag_name": "v1.0.0", "prerelease": false, "draft": false, "assets": []},
        ]))
        .unwrap();
        let listed = |v: &str| -> ModVersion {
            serde_json::from_value(serde_json::json!({
                "version": v,
                "asset": {
                    "url": format!("https://github.com/o/r/releases/download/v{v}/Mod.zip"),
                    "sha256": "0".repeat(64),
                    "size": 1
                },
                "install": [{"from": "a.asi", "to": "{mods}/"}]
            }))
            .unwrap()
        };
        assert!(takes_prereleases(&listed("1.2.0"), &releases));
        assert!(!takes_prereleases(&listed("1.0.0"), &releases));
        // Not among the releases read: only the version itself can tell.
        assert!(!takes_prereleases(&listed("0.1.0"), &releases));
        assert!(takes_prereleases(&listed("0.1.0-alpha"), &releases));
    }

    #[test]
    fn tags_of_several_mods_in_one_repo_are_told_apart() {
        assert_eq!(split_tag("v1.2.0"), (String::new(), "1.2.0".into()));
        assert_eq!(split_tag("1.2"), (String::new(), "1.2".into()));
        assert_eq!(
            split_tag("wanted-manager-v1.0.1"),
            ("wanted-manager".into(), "1.0.1".into())
        );
        assert_eq!(
            split_tag("v2.0-beta.2"),
            (String::new(), "2.0-beta.2".into())
        );
        assert_eq!(
            tag_of("https://github.com/o/r/releases/download/save-studio-v3.0.0/SaveStudio.zip")
                .as_deref(),
            Some("save-studio-v3.0.0")
        );
        assert_eq!(
            tag_of("https://github.com/o/r/archive/refs/tags/v1.4.zip").as_deref(),
            Some("v1.4")
        );
    }

    #[test]
    fn new_files_that_no_rule_places_are_reported() {
        let l = |v: &[&str]| v.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        let old = l(&["Mod-1.0/extra.dat", "Mod-1.0/README.md"]);
        let new = l(&[
            "Mod-1.1/extra.dat",
            "Mod-1.1/README.md",
            "Mod-1.1/CHANGELOG.txt",
            "Mod-1.1/install.ps1",
            "Mod-1.1/source/main.txt",
            "Mod-1.1/voices/a.opus",
            "Mod-1.1/voices/b.opus",
            "Mod-1.1/base.bin",
        ]);
        let found = new_leftovers(&old, &new, |s| s.replace("1.0", "1.1"));
        assert_eq!(
            by_folder(&found),
            "Mod-1.1/base.bin, Mod-1.1/voices/ (2 files)"
        );
        assert!(new_leftovers(&new, &new, |s| s.to_string()).is_empty());
    }

    #[test]
    fn repository_pictures_put_a_banner_first_and_skip_game_assets() {
        let f = |p: &str| (p.to_string(), 50_000u64);
        let files = vec![
            f("art/banner-1280x720.png"),
            f("art/gallery-1-guard.png"),
            f("art/icon-256.png"),
            f("data/Mod/ui/banner.png"),
            f("images/screenshot 1.png"),
            f("docs/cover.png"),
            f("README.md"),
            ("screenshots/tiny.png".to_string(), 100),
        ];
        let got = tree_images(
            &files,
            &Repo::parse("https://github.com/o/r").unwrap(),
            "main",
        );
        let base = "https://raw.githubusercontent.com/o/r/main/";
        assert_eq!(
            got,
            vec![
                format!("{base}art/banner-1280x720.png"),
                format!("{base}art/gallery-1-guard.png"),
                format!("{base}images/screenshot%201.png"),
            ]
        );
    }

    #[test]
    fn flags_password_and_external_hosts() {
        let f = readme_flags("Download: https://mega.nz/file/x  Password: 123");
        assert!(f.iter().any(|x| x.contains("password")));
        assert!(f.iter().any(|x| x.contains("mega.nz")));
        assert!(readme_flags("Press F4 in the game.").is_empty());
    }

    #[test]
    fn parses_repos() {
        let ab = |r: Repo| (r.host, r.owner, r.name);
        let gh = || ("github.com".to_string(), "a".to_string(), "b".to_string());
        assert_eq!(ab(parse_repo("a/b").unwrap()), gh());
        assert_eq!(ab(parse_repo("https://github.com/a/b/").unwrap()), gh());
        assert_eq!(
            ab(parse_repo("https://git.gtahub.st/seven/homestead").unwrap()),
            ("git.gtahub.st".into(), "seven".into(), "homestead".into())
        );
        assert!(parse_repo("nope").is_err());
    }

    #[test]
    fn gitea_readme_pictures_point_at_raw_files() {
        let home = Repo::parse("https://git.gtahub.st/seven/homestead").unwrap();
        let md = "![a](assets/homes.jpg) <img src=\"https://git.gtahub.st/seven/homestead/src/branch/main/assets/settings.png\"> \
                  <img src=\"https://git.gtahub.st/seven/homestead/releases/download/v1/phone.jpg\">";
        assert_eq!(
            readme_images(md, &home, "main"),
            vec![
                "https://git.gtahub.st/seven/homestead/raw/branch/main/assets/homes.jpg"
                    .to_string(),
                "https://git.gtahub.st/seven/homestead/raw/branch/main/assets/settings.png"
                    .to_string(),
            ]
        );
    }
}
