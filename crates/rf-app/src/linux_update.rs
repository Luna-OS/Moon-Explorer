//! Updates on Linux (installer.rs is Windows' and Velopack's). The newest release is looked up on GitHub like there:
//!  * an AppImage updates itself: the new one is downloaded beside it, checked against the release's SHA-256 list, and takes its
//!    place in one rename, so there is always a whole program at that path; "Restart to update" starts it;
//!  * a package (.deb, .rpm) belongs to the system's package manager: the card says that there is a newer version, and its button
//!    opens the release page.
//!
//! Nothing here runs on the interface thread: the checks are called from the background executor.

use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use gpui::{App, AsyncApp};
use sha2::{Digest, Sha256};

use super::linux_stubs::installer::{REPO, State};

const LATEST: &str = "https://api.github.com/repos/Luna-OS/Moon-Explorer/releases/latest";
const SUMS: &str = "moon-explorer-linux-SHA256SUMS";
/// No download is larger: the AppImage is well under this.
const MOST: u64 = 1 << 30;

static STATE: Mutex<State> = Mutex::new(State::Idle);
static READY_SINCE: Mutex<Option<Instant>> = Mutex::new(None);
/// One check or download at a time.
static RUNNING: AtomicBool = AtomicBool::new(false);

pub fn state() -> State {
    STATE.lock().unwrap_or_else(|e| e.into_inner()).clone()
}

fn set(s: State) {
    if matches!(s, State::Ready(_)) {
        *READY_SINCE.lock().unwrap_or_else(|e| e.into_inner()) = Some(Instant::now());
    }
    *STATE.lock().unwrap_or_else(|e| e.into_inner()) = s;
}

pub fn ready_since() -> Option<Instant> {
    *READY_SINCE.lock().unwrap_or_else(|e| e.into_inner())
}

pub fn busy() -> bool {
    matches!(state(), State::Checking | State::Downloading(..) | State::Preparing(_))
}

/// The AppImage this program runs from (its runtime says so), if it can be replaced: its folder must take a new file.
fn appimage() -> Option<PathBuf> {
    let p = PathBuf::from(std::env::var_os("APPIMAGE")?);
    let probe = p.with_file_name(format!(".moon-explorer-update-{}", std::process::id()));
    let can = p.is_file() && std::fs::write(&probe, b"").is_ok();
    let _ = std::fs::remove_file(&probe);
    can.then_some(p)
}

/// "v1.2.3" or "1.2.3" as numbers; `None` for anything else, a beta included.
fn numbers(v: &str) -> Option<[u64; 3]> {
    let mut parts = v.trim().trim_start_matches('v').split('.').map(|n| n.parse::<u64>().ok());
    let out = [parts.next()??, parts.next()??, parts.next()??];
    parts.next().is_none().then_some(out)
}

fn is_newer(found: &str, than: &str) -> bool {
    match (numbers(found), numbers(than.split('-').next().unwrap_or(than))) {
        (Some(a), Some(b)) => a > b || (a == b && than.contains('-')),
        _ => false,
    }
}

/// The sum of `file` in a `sha256sum` list.
fn sum_of<'a>(list: &'a str, file: &str) -> Option<&'a str> {
    list.lines().find_map(|l| {
        let (sum, name) = l.split_once(char::is_whitespace)?;
        (name.trim_start().trim_start_matches('*') == file && sum.len() == 64).then_some(sum)
    })
}

fn get(url: &str, limit: Duration) -> Result<ureq::http::Response<ureq::Body>, String> {
    let r = crate::addons::agent_with(limit, url).get(url).header("User-Agent", "moon-explorer").call().map_err(|e| e.to_string())?;
    match r.status().as_u16() {
        200 => Ok(r),
        s => Err(format!("HTTP {s}")),
    }
}

fn newest() -> Result<String, String> {
    let mut r = get(LATEST, Duration::from_secs(30))?;
    let text = r.body_mut().with_config().limit(4 << 20).read_to_string().map_err(|e| e.to_string())?;
    let json: serde_json::Value = serde_json::from_str(&text).map_err(|e| e.to_string())?;
    json["tag_name"].as_str().map(|t| t.trim_start_matches('v').to_string()).ok_or_else(|| "tag_name".to_string())
}

/// Downloads the AppImage of `version` beside `mine`, checks it and puts it in its place.
fn fetch(version: &str, mine: &Path) -> Result<(), String> {
    let file = format!("moon-explorer-linux-{}.AppImage", std::env::consts::ARCH);
    let base = format!("{REPO}/releases/download/v{version}");
    let list = get(&format!("{base}/{SUMS}"), Duration::from_secs(30))?.body_mut().with_config().limit(1 << 20).read_to_string().map_err(|e| e.to_string())?;
    let want = sum_of(&list, &file).ok_or_else(|| format!("{SUMS}: {file}"))?;
    let part = mine.with_file_name(format!(".{file}.part"));
    let done = (|| {
        let mut r = get(&format!("{base}/{file}"), Duration::from_secs(1800))?;
        let total = r.headers().get("content-length").and_then(|v| v.to_str().ok()).and_then(|v| v.parse::<u64>().ok()).unwrap_or(0);
        let mut body = r.body_mut().with_config().limit(MOST).reader();
        let mut out = std::fs::File::create(&part).map_err(|e| e.to_string())?;
        let (mut hash, mut buf, mut got) = (Sha256::new(), vec![0u8; 256 << 10], 0u64);
        loop {
            let n = body.read(&mut buf).map_err(|e| e.to_string())?;
            if n == 0 {
                break;
            }
            hash.update(&buf[..n]);
            out.write_all(&buf[..n]).map_err(|e| e.to_string())?;
            got += n as u64;
            if let Some(pct) = (got * 100).checked_div(total) {
                set(State::Downloading(version.to_string(), pct.min(100) as u8));
            }
        }
        let sum: String = hash.finalize().iter().map(|b| format!("{b:02x}")).collect();
        if !sum.eq_ignore_ascii_case(want) {
            return Err(format!("{file}: SHA-256"));
        }
        set(State::Preparing(version.to_string()));
        use std::os::unix::fs::PermissionsExt;
        out.set_permissions(std::fs::Permissions::from_mode(0o755)).map_err(|e| e.to_string())?;
        out.sync_all().map_err(|e| e.to_string())?;
        drop(out);
        // (the running program keeps its own file: a rename does not touch what is open)
        std::fs::rename(&part, mine).map_err(|e| e.to_string())
    })();
    if done.is_err() {
        let _ = std::fs::remove_file(&part);
    }
    done
}

/// Looks for a newer version, and downloads it when `download` says so and this is an AppImage. Blocks.
pub fn check(download: bool) {
    run(download, false);
}

/// The card's Download button. Blocks.
pub fn download_available() {
    if appimage().is_some() {
        run(true, false);
    } else {
        let _ = std::process::Command::new("xdg-open").arg(format!("{REPO}/releases/latest")).spawn().map(|mut c| std::thread::spawn(move || c.wait()));
    }
}

/// `quiet`: a check by itself; a failure (no network) leaves the card as it was.
fn run(download: bool, quiet: bool) {
    // a version that waits for its restart is not downloaded again
    if RUNNING.swap(true, Ordering::AcqRel) {
        return;
    }
    let before = state();
    set(State::Checking);
    let this = env!("CARGO_PKG_VERSION");
    let have = if let State::Ready(v) = &before { v.as_str() } else { this };
    set(match newest() {
        Ok(v) if is_newer(&v, have) => match appimage().filter(|_| download) {
            Some(mine) => {
                set(State::Downloading(v.clone(), 0));
                fetch(&v, &mine).map_or_else(State::Failed, |()| State::Ready(v))
            }
            None => State::Available(v),
        },
        Ok(_) if matches!(before, State::Ready(_)) => before,
        Ok(_) => State::UpToDate,
        Err(e) if quiet => {
            log::info!("update check: {e}");
            before
        }
        Err(e) => State::Failed(e),
    });
    RUNNING.store(false, Ordering::Release);
}

pub async fn redraw_while_busy(cx: &mut AsyncApp) {
    cx.background_executor().timer(Duration::from_millis(50)).await;
    while busy() {
        cx.update(|cx| cx.refresh_windows());
        cx.background_executor().timer(Duration::from_millis(150)).await;
    }
    cx.update(|cx| cx.refresh_windows());
}

/// A look half a minute after the start and every two hours, while "Download updates automatically" is on. Not in a test copy.
pub fn spawn_checks(cx: &mut App, on_change: impl Fn(&mut App) + 'static) {
    if std::env::var_os("RUSTYFILES_CONFIG_DIR").is_some() {
        return;
    }
    cx.spawn(async move |cx| {
        let mut wait = Duration::from_secs(30);
        loop {
            cx.background_executor().timer(wait).await;
            wait = Duration::from_secs(2 * 3600);
            if !cx.update(|cx| cx.global::<crate::settings::Settings>().auto_update) {
                continue;
            }
            cx.background_executor().spawn(async { run(true, true) }).await;
            cx.update(|cx| on_change(cx));
        }
    })
    .detach();
}

/// Starts the new AppImage, which waits for nothing of this one, and ends.
pub fn restart_to_update_saving(cx: &mut App) {
    cx.defer(|cx| {
        crate::workspace::save_all_sessions(cx);
        let Some(mine) = std::env::var_os("APPIMAGE").filter(|_| matches!(state(), State::Ready(_))) else { return };
        // (a shell waits until this process is gone: a second start would only hand its folder over to the first)
        let started = std::process::Command::new("sh")
            .args(["-c", "while kill -0 \"$1\" 2>/dev/null; do sleep 0.1; done; exec \"$2\"", "sh", &std::process::id().to_string()])
            .arg(mine)
            .env_remove("APPIMAGE")
            .env_remove("APPDIR")
            .spawn();
        match started {
            Ok(_) => cx.quit(),
            Err(e) => set(State::Failed(e.to_string())),
        }
    });
}

#[cfg(test)]
mod tests {
    use super::{is_newer, sum_of};

    #[test]
    fn only_a_newer_stable_version_counts() {
        assert!(is_newer("v0.7.1", "0.7.0"));
        assert!(is_newer("0.10.0", "0.9.9"));
        assert!(!is_newer("0.7.0", "0.7.0"));
        assert!(!is_newer("0.6.9", "0.7.0"));
        assert!(!is_newer("0.8.0-beta.1", "0.7.0"), "a beta is never offered");
        assert!(is_newer("0.8.0", "0.8.0-beta.1"), "a beta moves on to its release");
        assert!(!is_newer("nonsense", "0.7.0"));
    }

    #[test]
    fn the_sum_is_the_named_files_own() {
        let (a, b) = ("a".repeat(64), "b".repeat(64));
        let list = format!("{a}  moon-explorer-linux-x86_64.deb\n{b} *moon-explorer-linux-x86_64.AppImage\nshort  x\n");
        assert_eq!(sum_of(&list, "moon-explorer-linux-x86_64.AppImage"), Some(b.as_str()));
        assert_eq!(sum_of(&list, "moon-explorer-linux-aarch64.AppImage"), None);
        assert_eq!(sum_of(&list, "x"), None);
    }
}
