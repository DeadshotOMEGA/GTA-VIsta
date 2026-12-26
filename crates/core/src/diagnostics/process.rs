use super::*;
use crate::crypto::sha256_file;
use std::io::{self, Read};
use std::process::{Command, Stdio};
use std::sync::OnceLock;
use std::thread;
use std::time::{Duration, Instant};

pub(super) const PINS: &str = include_str!("../../data/diagnostic-hashes.json");
const ENTRY: &str = include_str!("readonly.py");
const MAX_JSON: usize = 8 * 1024 * 1024;
const LIMIT: Duration = Duration::from_secs(30);
const UNAVAILABLE: &str =
    "The private diagnostic tools are missing or damaged. Restore the complete GTA VIsta preview.";

fn pins() -> &'static BTreeMap<String, String> {
    static MAP: OnceLock<BTreeMap<String, String>> = OnceLock::new();
    MAP.get_or_init(|| serde_json::from_str(PINS).expect("built-in diagnostic resource list"))
}

/// Check the complete load path, including the isolated ._pth file and DLLs.
/// Also reject extra modules that could shadow the pinned standard library.
pub(super) fn verify(dir: &Path) -> Result<()> {
    let missing = || Error::Other(UNAVAILABLE.into());
    if !dir.is_absolute() || !plain(dir, true) {
        return Err(missing());
    }
    let mut count = 0;
    for entry in walkdir::WalkDir::new(dir).follow_links(false) {
        let e = entry.map_err(|_| missing())?;
        if !plain(e.path(), e.file_type().is_dir()) {
            return Err(missing());
        }
        if e.file_type().is_dir() {
            continue;
        }
        let key = e
            .path()
            .strip_prefix(dir)
            .map_err(|_| missing())?
            .to_string_lossy()
            .replace('\\', "/");
        if matches!(key.as_str(), "VISE-LICENSE.txt" | "python/LICENSE.txt") {
            continue;
        }
        let hash = pins().get(&key).ok_or_else(missing)?;
        if e.metadata().map_err(|_| missing())?.len() > 64 * 1024 * 1024
            || &sha256_file(e.path()).map_err(|_| missing())? != hash
        {
            return Err(missing());
        }
        count += 1;
    }
    if count != pins().len() {
        return Err(missing());
    }
    Ok(())
}

fn python(dir: &Path, root: &Path, program: &str) -> Result<Command> {
    let expected = pins()
        .get(program)
        .ok_or_else(|| Error::Invalid(UNAVAILABLE.into()))?;
    let mut cmd = Command::new(dir.join("python/python.exe"));
    cmd.env_clear()
        .current_dir(dir)
        .args(["-I", "-S", "-B", "-X", "utf8", "-c", ENTRY])
        .arg(dir)
        .arg(root)
        .arg(dir.join(program))
        .arg(expected);
    if let Some(system) = std::env::var_os("SystemRoot") {
        cmd.env("SystemRoot", &system)
            .env("WINDIR", &system)
            .env("PATH", PathBuf::from(system).join("System32"));
    }
    Ok(cmd)
}

pub(super) fn doctor(dir: &Path, root: &Path, stop: &AtomicBool) -> Result<(Vec<u8>, i32)> {
    run(
        python(dir, root, "tools/vise-manage.py")?
            .args(["doctor", "--target"])
            .arg(root)
            .args(["--platform", "windows", "--json"]),
        stop,
        LIMIT,
        MAX_JSON,
    )
}

pub(super) fn validate(
    dir: &Path,
    root: &Path,
    version: &str,
    files: &[PathBuf],
    stop: &AtomicBool,
) -> Result<(Vec<u8>, i32)> {
    let program = format!("{version}/tools/validate-luau-scripts.py");
    run(
        python(dir, root, &program)?
            .arg("--json")
            .arg("--natives")
            .arg(dir.join("profiles/natives.1.0.2.1.json"))
            .arg("--patches")
            .arg(dir.join("tools/ragetools-pr-patches.json"))
            .arg("--")
            .args(files),
        stop,
        LIMIT,
        MAX_JSON,
    )
}

fn run(
    cmd: &mut Command,
    stop: &AtomicBool,
    limit: Duration,
    max: usize,
) -> Result<(Vec<u8>, i32)> {
    cancelled(stop)?;
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x0800_0000);
    }
    let start = Instant::now();
    let mut child = cmd
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .ctx(|| "starting the private diagnostic runtime".into())?;
    let pipe = child.stdout.take().expect("piped stdout");
    let reader = thread::spawn(move || -> io::Result<Vec<u8>> {
        let mut data = vec![];
        pipe.take(max as u64 + 1).read_to_end(&mut data)?;
        Ok(data)
    });
    let status = loop {
        if let Err(err) = cancelled(stop) {
            break Err(err);
        }
        if start.elapsed() >= limit {
            break Err(Error::Other("Diagnostic check timed out.".into()));
        }
        match child.try_wait() {
            Ok(Some(status)) => break Ok(status.code().unwrap_or(-1)),
            Ok(None) => thread::sleep(Duration::from_millis(15)),
            Err(_) => break Err(Error::Other("Unable to read diagnostic status.".into())),
        }
    };
    if status.is_err() {
        let _ = child.kill();
        let _ = child.wait();
    }
    let bytes = reader
        .join()
        .map_err(|_| Error::Other("Diagnostic output unavailable.".into()))?
        .ctx(|| "reading diagnostic output".into())?;
    let code = status?;
    if bytes.len() > max {
        return Err(Error::Other(
            "Diagnostic report exceeded the output limit.".into(),
        ));
    }
    if !matches!(code, 0 | 1) || bytes.is_empty() {
        return Err(Error::Other(
            "The VISE check could not finish. Check the runner, profile and diagnostic resources."
                .into(),
        ));
    }
    Ok((bytes, code))
}

#[cfg(all(test, windows))]
mod tests {
    use super::*;
    #[test]
    fn child_time_and_output_are_limited_and_cancellation_reaps_it() {
        let dir = super::super::tests::runtime();
        if !dir.join("python/python.exe").is_file() {
            return;
        }
        let python = || {
            let mut c = Command::new(dir.join("python/python.exe"));
            c.args(["-I", "-S", "-B", "-c"]);
            c
        };
        let stopped = AtomicBool::new(false);
        let timeout = run(
            python().arg("import time;time.sleep(8)"),
            &stopped,
            Duration::from_millis(150),
            128,
        )
        .unwrap_err();
        assert!(timeout.to_string().contains("timed out"));
        assert!(
            run(python().arg("print('x' * 3000)"), &stopped, LIMIT, 128)
                .unwrap_err()
                .to_string()
                .contains("output limit")
        );
        thread::scope(|scope| {
            scope.spawn(|| {
                thread::sleep(Duration::from_millis(120));
                stopped.store(true, Ordering::Release);
            });
            let err = run(
                python().arg("import time;time.sleep(8)"),
                &stopped,
                LIMIT,
                128,
            )
            .unwrap_err();
            assert!(err.to_string().contains("cancelled"));
        });
    }
}
