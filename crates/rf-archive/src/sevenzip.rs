//! 7-Zip as the second engine, as in Moon Zip ("the real 7-Zip inside"): the official 7-Zip (7z.exe and 7z.dll, put into the `7zip`
//! folder next to the program by scripts/fetch-7zip.ps1) does what our own engine does not:
//!
//! * reads, lists and extracts the formats only 7-Zip knows: cab, wim, dmg, deb, rpm, msi, vhd(x), squashfs, arj, lzh and more
//!   ([`SUFFIXES`]);
//! * tests any archive it reads ([`test`]);
//! * writes with the methods our writers do not have: LZMA, PPMd and BZip2 in 7z; Deflate64, BZip2 and LZMA in zip ([`Method`]).
//!
//! Everything else stays with our own engine, which is faster. Every function here is blocking: call it off the UI thread. 7-Zip runs
//! as a child process, with its console output in UTF-8 (`-sccUTF-8`) and never asking anything on the console: a password switch is
//! always given (`NO_PASSWORD` when the user gave none, which 7-Zip answers with "Wrong password", turned into
//! [`PasswordError::Required`]).

use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::mpsc::RecvTimeoutError;

use anyhow::{Result, bail};

use crate::{ArchiveEntry, Cancelled, ExtractStats, PasswordError, Progress};

/// Stands in for "no password" on 7-Zip's command line.
const NO_PASSWORD: &str = "moon-explorer:no-password";

/// Formats only 7-Zip reads, by name suffix (lowercase, longest first where one ends another). Opened read-only.
pub(crate) const SUFFIXES: &[&str] = &[
    ".squashfs", ".cramfs", ".qcow2c", ".qcow2", ".qcow", ".vhdx", ".vmdk", ".hfsx", ".lzma", ".cpio", ".ext2", ".ext3", ".ext4",
    ".apfs", ".ntfs", ".cab", ".wim", ".swm", ".esd", ".dmg", ".hfs", ".deb", ".rpm", ".msi", ".msp", ".vhd", ".vdi", ".arj", ".lzh",
    ".lha", ".chm", ".chi", ".chq", ".chw", ".xar", ".pkg", ".apm", ".mbr", ".gpt", ".fat", ".taz", ".z",
];

/// The compression method of an archive 7-Zip writes. `None` in [`crate::CompressOptions::method`] (or the format's own method:
/// LZMA2 for 7z, Deflate for zip) keeps our own writers.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Method {
    Lzma2,
    Lzma,
    Ppmd,
    Bzip2,
    Deflate,
    Deflate64,
}

impl Method {
    /// 7-Zip's name for it (`-m0=<name>`).
    pub fn name(self) -> &'static str {
        match self {
            Method::Lzma2 => "LZMA2",
            Method::Lzma => "LZMA",
            Method::Ppmd => "PPMd",
            Method::Bzip2 => "BZip2",
            Method::Deflate => "Deflate",
            Method::Deflate64 => "Deflate64",
        }
    }

    /// The methods 7-Zip offers for a format; empty for the tar family (the outer compression is the format).
    pub fn for_format(format: crate::Format) -> &'static [Method] {
        match format {
            crate::Format::SevenZ => &[Method::Lzma2, Method::Lzma, Method::Ppmd, Method::Bzip2],
            crate::Format::Zip => &[Method::Deflate, Method::Deflate64, Method::Bzip2, Method::Lzma],
            _ => &[],
        }
    }

    /// Whether our own writer already uses this method for the format (then 7-Zip is not needed).
    pub fn is_native(self, format: crate::Format) -> bool {
        matches!((format, self), (crate::Format::SevenZ, Method::Lzma2) | (crate::Format::Zip, Method::Deflate))
    }
}

/// 7-Zip's program: `MOON_EXPLORER_7Z` when set (tests, a 7-Zip of the user's own), else `7zip\7z.exe` next to this program (the
/// installed and portable copies; `target\<profile>\7zip` in a build), `Contents/Helpers/7zz` in the Mac app and
/// `/usr/lib/moon-explorer/7zz` beside the Linux packages' `/usr/bin`. Elsewhere than Windows also `7zz` on the PATH.
pub fn exe() -> Option<PathBuf> {
    if let Some(p) = std::env::var_os("MOON_EXPLORER_7Z").map(PathBuf::from).filter(|p| p.is_file()) {
        return Some(p);
    }
    let here = std::env::current_exe().ok()?;
    let dir = here.parent()?;
    let name = if cfg!(windows) { "7z.exe" } else { "7zz" };
    // (a test binary lives in target\<profile>\deps, the program in target\<profile>)
    for d in [Some(dir), dir.parent()].into_iter().flatten() {
        for folder in if cfg!(windows) { &["7zip"][..] } else { &["7zip", "Helpers", "lib/moon-explorer"][..] } {
            let p = d.join(folder).join(name);
            if p.is_file() {
                return Some(p);
            }
        }
    }
    if cfg!(windows) {
        return None;
    }
    std::env::var_os("PATH").and_then(|paths| std::env::split_paths(&paths).map(|d| d.join("7zz")).find(|p| p.is_file()))
}

/// Whether 7-Zip is there to use.
pub fn available() -> bool {
    exe().is_some()
}

/// Whether the name (lowercase) is one of the formats only 7-Zip reads.
pub(crate) fn handles_name(lower_name: &str) -> bool {
    SUFFIXES.iter().any(|s| lower_name.len() > s.len() && lower_name.ends_with(s))
}

fn need_exe() -> Result<PathBuf> {
    exe().ok_or_else(|| anyhow::anyhow!(crate::tr::tr("7-Zip bulunamadı: bu iş için Moon Explorer'ın yanındaki 7-Zip gerekiyor")))
}

fn command(exe: &Path) -> Command {
    let mut c = Command::new(exe);
    c.stdin(Stdio::null());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        // (7z.exe is a console program: no console window for it)
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        c.creation_flags(CREATE_NO_WINDOW);
    }
    c
}

const COMMON: [&str; 3] = ["-sccUTF-8", "-bb0", "-y"];

fn read_password(password: Option<&str>) -> String {
    format!("-p{}", password.filter(|p| !p.is_empty()).unwrap_or(NO_PASSWORD))
}

/// What 7-Zip's error text means: a password problem, or the message to show.
fn failure(output: &str, password: Option<&str>) -> anyhow::Error {
    if output.contains("Wrong password") || output.contains("Cannot open encrypted archive") {
        let pw = password.filter(|p| !p.is_empty());
        return anyhow::Error::new(if pw.is_some() { PasswordError::Wrong } else { PasswordError::Required });
    }
    let msg = output
        .lines()
        .map(str::trim)
        .filter(|l| l.starts_with("ERROR:") || l.starts_with("Can not") || l.starts_with("Cannot") || l.contains("is not supported"))
        .map(|l| l.trim_start_matches("ERROR:").trim())
        .collect::<Vec<_>>()
        .join("; ");
    let msg = if msg.is_empty() { output.lines().rev().find(|l| !l.trim().is_empty()).unwrap_or("").trim().to_string() } else { msg };
    anyhow::anyhow!(crate::tr::tr("7-Zip hata verdi: {msg}").replace("{msg}", &msg))
}

fn run(args: &[String], password: Option<&str>) -> Result<String> {
    let exe = need_exe()?;
    let out = command(&exe)
        .args(args)
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .output()
        .map_err(|e| anyhow::anyhow!(crate::tr::tr("7-Zip çalıştırılamadı: {err}").replace("{err}", &e.to_string())))?;
    let text = format!("{}{}", String::from_utf8_lossy(&out.stdout), String::from_utf8_lossy(&out.stderr));
    if out.status.success() { Ok(text) } else { Err(failure(&text, password)) }
}

// ---------------------------------------------------------------- listing

/// Lists `archive` (`7z l -slt`).
pub fn list(archive: &Path, password: Option<&str>) -> Result<Vec<ArchiveEntry>> {
    let args = vec!["l".into(), "-slt".into(), COMMON[0].into(), COMMON[1].into(), COMMON[2].into(), read_password(password), "--".into(), arg(archive)];
    let text = run(&args, password)?;
    Ok(parse_listing(&text))
}

fn arg(p: &Path) -> String {
    p.to_string_lossy().into_owned()
}

/// The entries of `7z l -slt` output: the blocks after the `----------` line, one `Key = value` per line, a blank line between.
pub(crate) fn parse_listing(text: &str) -> Vec<ArchiveEntry> {
    let Some((_, body)) = text.split_once("\n----------") else { return Vec::new() };
    let mut out = Vec::new();
    let mut cur: Option<ArchiveEntry> = None;
    for line in body.lines() {
        let line = line.trim_end_matches('\r');
        if line.trim().is_empty() {
            out.extend(cur.take());
            continue;
        }
        let Some((key, value)) = line.split_once(" = ").or_else(|| line.strip_suffix(" =").map(|k| (k, ""))) else { continue };
        if key == "Path" {
            out.extend(cur.take());
            cur = Some(ArchiveEntry { path: value.replace('\\', "/"), size: 0, packed: 0, is_dir: false, modified_ms: 0, encrypted: false, is_link: false });
            continue;
        }
        let Some(e) = cur.as_mut() else { continue };
        match key {
            "Folder" => e.is_dir = value == "+",
            "Attributes" => e.is_dir |= value.starts_with('D'),
            "Size" => e.size = value.parse().unwrap_or(0),
            "Packed Size" => e.packed = value.parse().unwrap_or(0),
            // (a tree inside a disk image or a SquashFS: the target of the link)
            "Symbolic Link" => e.is_link = !value.is_empty(),
            "Encrypted" => e.encrypted = value == "+",
            "Modified" => e.modified_ms = local_ms(value).unwrap_or(0),
            _ => {}
        }
    }
    out.extend(cur);
    out.retain(|e| !e.path.is_empty());
    out
}

/// `2026-12-12 14:19:11.6742561` (7-Zip writes the local time) in Unix milliseconds.
fn local_ms(value: &str) -> Option<i64> {
    use chrono::TimeZone as _;
    let whole = value.split('.').next()?.trim();
    let naive = chrono::NaiveDateTime::parse_from_str(whole, "%Y-%m-%d %H:%M:%S").ok()?;
    let frac_ms = value.split_once('.').and_then(|(_, f)| f.get(..3.min(f.len()))).and_then(|f| format!("{f:0<3}").parse::<i64>().ok()).unwrap_or(0);
    Some(chrono::Local.from_local_datetime(&naive).earliest()?.timestamp_millis() + frac_ms)
}

// ---------------------------------------------------------------- extracting and testing

/// Reads 7-Zip's progress (`-bsp1`: " 45% 3 - name", rewritten in place with backspaces) from `child`'s stdout, reporting it
/// through `on_percent`, and ends the process when `cancelled` says so. Returns all the text it printed.
fn follow(mut child: Child, on_percent: &mut dyn FnMut(u64, &str), cancelled: &dyn Fn() -> bool) -> Result<(bool, String)> {
    let mut stdout = child.stdout.take().expect("stdout is piped");
    let stderr = child.stderr.take().expect("stderr is piped");
    // stderr on a thread of its own, so a full pipe never blocks the process
    let err_reader = std::thread::spawn(move || {
        let mut s = String::new();
        let _ = std::io::BufReader::new(stderr).read_to_string(&mut s);
        s
    });
    // stdout on another one; this thread watches for a cancel
    let (tx, rx) = std::sync::mpsc::channel::<Vec<u8>>();
    let out_reader = std::thread::spawn(move || {
        let mut buf = [0u8; 4096];
        loop {
            match stdout.read(&mut buf) {
                Ok(0) | Err(_) => break,
                Ok(n) => {
                    if tx.send(buf[..n].to_vec()).is_err() {
                        break;
                    }
                }
            }
        }
    });
    let mut all = Vec::new();
    let mut pending = Vec::new();
    loop {
        if cancelled() {
            let _ = child.kill();
            let _ = child.wait();
            let _ = out_reader.join();
            return Err(Cancelled.into());
        }
        match rx.recv_timeout(std::time::Duration::from_millis(100)) {
            Ok(chunk) => {
                all.extend_from_slice(&chunk);
                pending.extend_from_slice(&chunk);
                // the progress pieces end at a backspace, a carriage return or a newline
                while let Some(i) = pending.iter().position(|b| matches!(b, b'\x08' | b'\r' | b'\n')) {
                    let piece = String::from_utf8_lossy(&pending[..i]).into_owned();
                    pending.drain(..=i);
                    if let Some((pct, name)) = parse_progress(&piece) {
                        on_percent(pct, name);
                    }
                }
            }
            Err(RecvTimeoutError::Timeout) => {
                if let Ok(Some(_)) = child.try_wait() {
                    // drain what is left
                    while let Ok(chunk) = rx.recv_timeout(std::time::Duration::from_millis(50)) {
                        all.extend_from_slice(&chunk);
                    }
                    break;
                }
            }
            Err(RecvTimeoutError::Disconnected) => break,
        }
    }
    let status = child.wait()?;
    let _ = out_reader.join();
    let err = err_reader.join().unwrap_or_default();
    Ok((status.success(), format!("{}{}", String::from_utf8_lossy(&all), err)))
}

/// " 45% 3 - docs/a.txt" → (45, "docs/a.txt"); " 45%" → (45, "").
pub(crate) fn parse_progress(piece: &str) -> Option<(u64, &str)> {
    let t = piece.trim_start();
    let (num, rest) = t.split_once('%')?;
    let pct = num.trim().parse::<u64>().ok()?;
    let name = rest.split_once(" - ").map_or("", |(_, n)| n.trim());
    Some((pct.min(100), name))
}

/// Extracts `archive` into `dest` (everything, or the archive paths in `only` with what is under them), replacing files that are
/// there. `total` is the listed size of what is extracted, for the progress.
pub fn extract(
    archive: &Path,
    dest: &Path,
    password: Option<&str>,
    only: &[String],
    total: u64,
    progress: &mut dyn FnMut(Progress),
    cancelled: &dyn Fn() -> bool,
) -> Result<()> {
    let exe = need_exe()?;
    let mut c = command(&exe);
    c.arg("x").args(COMMON).args(["-bsp1", "-bso1", "-bse2"]).arg(read_password(password)).arg("-aoa").arg(format!("-o{}", dest.display()));
    c.arg("--").arg(archive).args(only);
    let child = c
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| anyhow::anyhow!(crate::tr::tr("7-Zip çalıştırılamadı: {err}").replace("{err}", &e.to_string())))?;
    let (ok, text) = follow(child, &mut |pct, name| progress(Progress { done_bytes: total * pct / 100, total_bytes: total, current: name.to_string() }), cancelled)?;
    if !ok {
        return Err(failure(&text, password));
    }
    progress(Progress { done_bytes: total, total_bytes: total, current: String::new() });
    Ok(())
}

/// Tests `archive` (`7z t`): `Ok` when every member decodes and its checksum matches.
pub fn test(archive: &Path, password: Option<&str>, progress: &mut dyn FnMut(Progress), cancelled: &dyn Fn() -> bool) -> Result<()> {
    let exe = need_exe()?;
    let child = command(&exe)
        .arg("t")
        .args(COMMON)
        .args(["-bsp1", "-bso1", "-bse2"])
        .arg(read_password(password))
        .arg("--")
        .arg(archive)
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| anyhow::anyhow!(crate::tr::tr("7-Zip çalıştırılamadı: {err}").replace("{err}", &e.to_string())))?;
    let (ok, text) = follow(child, &mut |pct, name| progress(Progress { done_bytes: pct, total_bytes: 100, current: name.to_string() }), cancelled)?;
    if ok { Ok(()) } else { Err(failure(&text, password)) }
}

/// Counts what an extraction made, from the listing (7-Zip says only "Files: n").
pub(crate) fn stats(entries: &[ArchiveEntry], only: &[String]) -> ExtractStats {
    let wanted = |p: &str| only.is_empty() || only.iter().any(|o| p == o || p.starts_with(&format!("{}/", o.trim_end_matches('/'))));
    let mut s = ExtractStats::default();
    for e in entries.iter().filter(|e| wanted(&e.path)) {
        if e.is_dir {
            s.dirs += 1;
        } else {
            s.files += 1;
            s.bytes += e.size;
        }
    }
    s
}

// ---------------------------------------------------------------- writing

/// The switches for a 7z or zip archive written with `method` at `level` (0 to 9).
pub(crate) fn write_switches(format: crate::Format, level: u32, method: Method, password: Option<&str>) -> Result<Vec<String>> {
    if !Method::for_format(format).contains(&method) {
        bail!(crate::tr::tr("Bu yöntem bu biçimle kullanılamaz"));
    }
    let mut out = vec![
        match format {
            crate::Format::SevenZ => "-t7z".to_string(),
            _ => "-tzip".to_string(),
        },
        format!("-mx{}", level.min(9)),
    ];
    if level > 0 {
        out.push(format!("-m0={}", method.name()));
    }
    if let Some(pw) = password.filter(|p| !p.is_empty()) {
        out.push(format!("-p{pw}"));
        match format {
            // the names are hidden too, as our own 7z writer does
            crate::Format::SevenZ => out.push("-mhe=on".into()),
            _ => out.push("-mem=AES256".into()),
        }
    }
    Ok(out)
}

/// Writes `dest` (a new file) from `sources` with 7-Zip: each source under its own name, a folder with what is under it, as our
/// writers do. `total` is the sources' size, for the progress.
pub(crate) fn compress(
    sources: &[PathBuf],
    dest: &Path,
    switches: &[String],
    total: u64,
    progress: &mut dyn FnMut(Progress),
    cancelled: &dyn Fn() -> bool,
) -> Result<()> {
    let exe = need_exe()?;
    let child = command(&exe)
        .arg("a")
        .args(COMMON)
        .args(["-bsp1", "-bso1", "-bse2"])
        .args(switches)
        .arg("--")
        .arg(dest)
        .args(sources)
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| anyhow::anyhow!(crate::tr::tr("7-Zip çalıştırılamadı: {err}").replace("{err}", &e.to_string())))?;
    let (ok, text) = follow(child, &mut |pct, name| progress(Progress { done_bytes: total * pct / 100, total_bytes: total, current: name.to_string() }), cancelled)?;
    if ok { Ok(()) } else { Err(failure(&text, None)) }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{CompressOptions, Format, Options};
    use std::fs;

    /// Copied from 7-Zip 26.03's `7z l -slt` of a WIM (header block, then the entries).
    const LISTING: &str = "\n7-Zip (z) 26.03 (x64)\n\nListing archive: x.wim\n\n--\nPath = x.wim\nType = wim\nPhysical Size = 301738\n\n----------\nPath = sub\nFolder = +\nSize = \nPacked Size = \nModified = 2026-12-12 14:19:11.6742561\nAttributes = D drwxr-xr-x\n\nPath = a.txt\nFolder = -\nSize = 6\nPacked Size = 6\nModified = 2026-12-12 14:19:11.6731268\nAttributes = A -rw-r--r--\nEncrypted = +\n\nPath = sub\\b.bin\nFolder = -\nSize = 300000\nPacked Size = 299990\nModified = 2026-12-12 14:19:11.6742561\nAttributes = A -rw-r--r--\n";

    #[test]
    fn the_listing_is_read_entry_by_entry_after_the_archive_block() {
        let e = parse_listing(LISTING);
        assert_eq!(e.iter().map(|e| e.path.as_str()).collect::<Vec<_>>(), ["sub", "a.txt", "sub/b.bin"]);
        assert!(e[0].is_dir && !e[1].is_dir && !e[2].is_dir);
        assert_eq!((e[2].size, e[2].packed), (300000, 299990));
        assert!(e[1].encrypted && !e[2].encrypted);
        assert!(e[1].modified_ms > 0, "the time is read");
        assert!(parse_listing("no entries here").is_empty());
    }

    #[test]
    fn progress_pieces_give_the_percent_and_the_name() {
        assert_eq!(parse_progress(" 45% 3 - docs/a.txt"), Some((45, "docs/a.txt")));
        assert_eq!(parse_progress("  7%"), Some((7, "")));
        assert_eq!(parse_progress("Everything is Ok"), None);
        assert_eq!(parse_progress("Scanning"), None);
    }

    #[test]
    fn a_wrong_or_missing_password_is_a_password_error() {
        let out = "ERROR: enc.7z : Cannot open encrypted archive. Wrong password?";
        assert_eq!(failure(out, None).downcast_ref::<PasswordError>(), Some(&PasswordError::Required));
        assert_eq!(failure(out, Some("x")).downcast_ref::<PasswordError>(), Some(&PasswordError::Wrong));
        let other = failure("ERROR: x.cab : Can not open the file as archive", None);
        assert!(other.downcast_ref::<PasswordError>().is_none());
        assert!(other.to_string().contains("Can not open the file as archive"), "{other}");
    }

    #[test]
    fn only_the_formats_7zip_alone_reads_go_to_it() {
        for n in ["a.cab", "x.wim", "pkg.deb", "p.rpm", "setup.msi", "disk.vhdx", "fs.squashfs", "old.lzh", "t.taz", "f.z"] {
            assert!(handles_name(n), "{n}");
        }
        for n in ["a.zip", "a.7z", "a.rar", "a.tar.xz", "a.iso", "a.gz", "a.lz", "notes.txt", "z", ".z"] {
            assert!(!handles_name(n), "{n}");
        }
    }

    #[test]
    fn the_write_switches_follow_the_choices() {
        assert_eq!(write_switches(Format::SevenZ, 9, Method::Ppmd, None).unwrap(), ["-t7z", "-mx9", "-m0=PPMd"]);
        assert_eq!(write_switches(Format::Zip, 5, Method::Deflate64, Some("pw")).unwrap(), ["-tzip", "-mx5", "-m0=Deflate64", "-ppw", "-mem=AES256"]);
        assert_eq!(write_switches(Format::SevenZ, 0, Method::Bzip2, Some("pw")).unwrap(), ["-t7z", "-mx0", "-ppw", "-mhe=on"]);
        assert!(write_switches(Format::Zip, 5, Method::Ppmd, None).is_err(), "PPMd is not a zip method here");
        assert!(write_switches(Format::TarGz, 5, Method::Lzma, None).is_err());
        assert!(Method::Lzma2.is_native(Format::SevenZ) && Method::Deflate.is_native(Format::Zip) && !Method::Lzma.is_native(Format::Zip));
    }

    // ---- with the real 7-Zip (the CI's Windows job puts it at MOON_EXPLORER_7Z; on Linux `7zz` on the PATH)

    fn scratch(tag: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("rf-7zip-{tag}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&d);
        fs::create_dir_all(d.join("src").join("sub")).unwrap();
        fs::write(d.join("src").join("a.txt"), b"hello moon").unwrap();
        fs::write(d.join("src").join("sub").join("b.bin"), (0..200_000u32).map(|i| (i * 7 % 251) as u8).collect::<Vec<_>>()).unwrap();
        fs::write(d.join("src").join("sub").join("\u{fc} name.txt"), "\u{fc}".as_bytes()).unwrap();
        d
    }

    fn no_progress(_: Progress) {}

    /// 7-Zip for the tests that need it. Missing, they pass without running, unless `MOON_EXPLORER_REQUIRE_7Z` is set (CI sets it,
    /// with the 7-Zip it fetched): there a missing 7-Zip is a failure, not a test that ran nothing.
    fn seven() -> Option<PathBuf> {
        let z = exe();
        if z.is_none() {
            assert!(std::env::var_os("MOON_EXPLORER_REQUIRE_7Z").is_none(), "MOON_EXPLORER_REQUIRE_7Z is set but 7-Zip was not found");
            eprintln!("7-Zip is not here: skipped");
        }
        z
    }

    /// A WIM (written by 7-Zip itself: our engine neither reads nor writes it) is listed, extracted whole and in part, and tested,
    /// all through the crate's ordinary functions.
    #[test]
    fn a_format_only_7zip_reads_is_listed_extracted_and_tested() {
        let Some(z) = seven() else { return };
        let d = scratch("wim");
        let wim = d.join("x.wim");
        let st = command(&z).arg("a").arg("-twim").args(COMMON).arg(&wim).arg(d.join("src").join("a.txt")).arg(d.join("src").join("sub")).output().unwrap();
        assert!(st.status.success(), "{}", String::from_utf8_lossy(&st.stdout));
        assert!(crate::is_supported(&wim));

        let mut names: Vec<_> = crate::list(&wim).unwrap().into_iter().map(|e| e.path).collect();
        names.sort();
        assert_eq!(names, ["a.txt", "sub", "sub/b.bin", "sub/\u{fc} name.txt"]);

        let out = d.join("out");
        let stats = crate::extract(&wim, &out, &mut no_progress, &|| false).unwrap();
        assert_eq!((stats.files, stats.dirs), (3, 1));
        assert_eq!(fs::read(out.join("a.txt")).unwrap(), b"hello moon");
        assert_eq!(fs::read(out.join("sub").join("\u{fc} name.txt")).unwrap(), "\u{fc}".as_bytes());

        let part = d.join("part");
        let opts = Options { only: vec!["sub".into()], ..Options::default() };
        crate::extract_with(&wim, &part, &opts, &mut no_progress, &|| false).unwrap();
        assert!(part.join("sub").join("b.bin").is_file() && !part.join("a.txt").exists(), "only the folder asked for");

        let limited = Options { max_bytes: Some(10), ..Options::default() };
        assert!(crate::extract_with(&wim, &d.join("limited"), &limited, &mut no_progress, &|| false).is_err(), "the size limit holds");

        crate::test_archive(&wim, &Options::default(), &mut no_progress, &|| false).unwrap();
        // a damaged copy fails the test
        let mut bytes = fs::read(&wim).unwrap();
        let mid = bytes.len() / 2;
        for b in &mut bytes[mid..mid + 64] {
            *b ^= 0x5a;
        }
        let bad = d.join("bad.wim");
        fs::write(&bad, bytes).unwrap();
        assert!(crate::test_archive(&bad, &Options::default(), &mut no_progress, &|| false).is_err());
        let _ = fs::remove_dir_all(&d);
    }

    /// A 7z with PPMd and a zip with Deflate64 and a password: written by 7-Zip through `compress_with`, read back the same way.
    #[test]
    fn a_method_our_writers_lack_is_written_by_7zip() {
        let Some(z) = seven() else { return };
        let d = scratch("method");
        let src = vec![d.join("src").join("a.txt"), d.join("src").join("sub")];

        let opts = CompressOptions { method: Some(Method::Ppmd), ..CompressOptions::default() };
        let st = crate::compress_with(&src, &d.join("p.7z"), Format::SevenZ, 9, &opts, &mut no_progress, &|| false).unwrap();
        let slt = String::from_utf8_lossy(&command(&z).args(["l", "-slt"]).args(COMMON).arg(&st.path).output().unwrap().stdout).into_owned();
        assert!(slt.to_uppercase().contains("METHOD = PPMD"), "{slt}");

        let opts = CompressOptions { method: Some(Method::Deflate64), password: Some("moon".into()), ..CompressOptions::default() };
        let st = crate::compress_with(&src, &d.join("d.zip"), Format::Zip, 7, &opts, &mut no_progress, &|| false).unwrap();
        let out = d.join("out");
        let read = Options { password: Some("moon".to_string().into()), ..Options::default() };
        extract(&st.path, &out, read.password.as_ref().map(|p| p.as_str()), &[], 0, &mut no_progress, &|| false).unwrap();
        assert_eq!(fs::read(out.join("a.txt")).unwrap(), b"hello moon");
        assert!(test(&st.path, None, &mut no_progress, &|| false).unwrap_err().downcast_ref::<PasswordError>().is_some());

        // split into parts as our writers do
        let opts = CompressOptions { method: Some(Method::Lzma), volume_size: Some(64 * 1024), ..CompressOptions::default() };
        let st = crate::compress_with(&src, &d.join("v.zip"), Format::Zip, 0, &opts, &mut no_progress, &|| false).unwrap();
        assert!(st.path.to_string_lossy().ends_with(".001"), "{}", st.path.display());
        let _ = fs::remove_dir_all(&d);
    }

    /// tar.xz and tar.bz2 are written by our own engine (no 7-Zip needed) and read back by it.
    #[test]
    fn tar_xz_and_tar_bz2_are_written_and_read_back() {
        let d = scratch("tarxz");
        let src = vec![d.join("src").join("a.txt"), d.join("src").join("sub")];
        for (format, name) in [(Format::TarXz, "t.tar.xz"), (Format::TarBz2, "t.tar.bz2")] {
            for level in [0, 5, 9] {
                let st = crate::compress_with(&src, &d.join(name), format, level, &CompressOptions::default(), &mut no_progress, &|| false).unwrap();
                assert!(st.path.to_string_lossy().ends_with(format.extension()));
                let mut names: Vec<_> = crate::list(&st.path).unwrap().into_iter().filter(|e| !e.is_dir).map(|e| e.path).collect();
                names.sort();
                assert_eq!(names, ["a.txt", "sub/b.bin", "sub/\u{fc} name.txt"], "{name} at {level}");
                let out = d.join(format!("out-{name}-{level}"));
                crate::extract(&st.path, &out, &mut no_progress, &|| false).unwrap();
                assert_eq!(fs::read(out.join("sub").join("b.bin")).unwrap(), fs::read(d.join("src").join("sub").join("b.bin")).unwrap());
                fs::remove_file(&st.path).unwrap();
            }
        }
        let _ = fs::remove_dir_all(&d);
    }
}
