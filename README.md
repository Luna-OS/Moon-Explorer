<p align="center">
  <img alt="Moon Explorer" src="crates/rf-app/assets/moon-explorer.png" width="96">
</p>

<h1 align="center">Moon Explorer</h1>

<p align="center">
  <b>A fast file manager for Windows, macOS and Linux, calmly under the moon.</b><br>
  Native Rust, drawn on the GPU: tabs, dual panes, archives that open like folders, a preview on <kbd>Space</kbd>,
  and the Moon night-sky look.
</p>

<p align="center">
  <a href="https://github.com/Luna-OS/Moon-Explorer/releases/latest/download/moon-explorer-win-Setup.exe"><b>Download for Windows</b></a> ·
  <a href="https://github.com/Luna-OS/Moon-Explorer/releases/latest/download/moon-explorer-mac.dmg"><b>Download for macOS</b></a> ·
  <a href="https://github.com/Luna-OS/Moon-Explorer/releases/latest/download/moon-explorer-linux-x86_64.AppImage"><b>Download for Linux</b></a>
</p>

## Based on rustyfiles

Moon Explorer is built on [rustyfiles](https://github.com/gelenmedya/rustyfiles) by Özer Güzel, a file manager written from
scratch in Rust that never waits on the disk. rustyfiles is MIT licensed; its copyright notice is kept in [LICENSE](LICENSE). The
engine, the features and the speed are rustyfiles'. Moon Explorer adds the Moon look:

- the Moon palette in the night and day themes (night blues, the lavender accent, cream text), instead of Windows' greys and accent
  colour;
- the Moon Explorer name, icon, wordmark and update splash;
- its own file and folder icons (`tools/make_file_icons.py`) and PDF pages in the preview pane;
- updates from this repository's releases.

Moon Explorer now stands on the version named in [`tools/upstream.json`](tools/upstream.json). A newer rustyfiles is brought in
with `python3 tools/upstream_sync.py <clone of rustyfiles>`, which renames it and merges it with our changes. Issue numbers in code
comments ("issue 93") refer to the rustyfiles tracker.

Up to 0.3.4, Moon Explorer was an Electron app. That version is in the history and in the
[0.3.4 release](https://github.com/Luna-OS/Moon-Explorer/releases/tag/v0.3.4).

## Archives, with Moon Zip's engine

Archives open like folders, and Moon Explorer extracts and creates them with its own fast Rust engine (zip, 7z, tar, tar.gz,
tar.xz, tar.bz2, tar.zst, RAR and ISO reading). Like [Moon Zip](https://github.com/Luna-OS/Moon-Zip), it also ships the official
**7-Zip** (26.03, `7zip` folder next to the program, fetched and checked by `scripts/fetch-7zip.ps1`), which adds:

- reading, browsing and extracting the formats only 7-Zip knows: CAB, WIM, DMG, DEB, RPM, MSI, VHD(X), SquashFS, ARJ, LZH and more;
- **Test archive** in the Extract menu;
- in **Create archive**: the methods LZMA, PPMd and BZip2 for 7z, Deflate64, BZip2 and LZMA for ZIP, beside the six levels
  (none, fastest, fast, normal, high, maximum), passwords and splitting into parts.

7-Zip is by Igor Pavlov, under the GNU LGPL (with the unRAR restriction); its `License.txt` is in the `7zip` folder.

## Default file manager

Moon Explorer can open folders for Windows: Win+E, folders on the desktop and other programs' "Show in folder". A new install turns
this on at its first start, unless another file manager already opens folders (then Home › Quick setup offers it). The switch is in
Settings, and turning it off or uninstalling gives Windows its own handling back.

## The right-click menu

The menu starts with what was clicked (picture, name, type, size), then a row of tiles for cut, copy, rename, delete and so on, then the
commands. Its settings are one click away, behind the small button at the top.

On Windows it can also come up **outside Moon Explorer**: in File Explorer's windows and on the desktop, in place of Windows' own menu
(Settings › Context menu › "Moon menu in File Explorer and on the desktop", off at first). Shift or Ctrl with the right click always
gives Windows' own menu. It works while Moon Explorer runs, in the background too. Items without a path (This PC, the Recycle Bin),
Explorer's Home page and windows that run as administrator keep Windows' menu.

## macOS

The Mac app is rustyfiles' AppKit app over the same Rust core, in the Moon look: tabs, dual pane, every view, Quick Look on
<kbd>Space</kbd>, archives as folders, bulk rename, disk usage, the Shelf, colour tags, Git status, Connect to Server and Ferry.
The Dock, the desktop and DirectLook stay on Windows. It needs macOS 26 (Tahoe) on Apple silicon or Intel, and updates itself
from this repository's releases.

[moon-explorer-mac.dmg](https://github.com/Luna-OS/Moon-Explorer/releases/latest/download/moon-explorer-mac.dmg) is not signed
with an Apple Developer ID: the first time, open System Settings › Privacy & Security and click **Open Anyway**.

## Linux

The app itself, over `crates/rf-linux` instead of the Windows layer. Three packages, for x86_64 and aarch64: an AppImage for any
distribution (make it executable and start it; it updates itself), a `.deb` for Debian and Ubuntu, and an `.rpm` for Fedora and
openSUSE. It needs glibc 2.30 and a Vulkan driver. The Dock, the desktop and the default file manager switches belong to Windows.

## Privacy

No telemetry, no analytics, no accounts. The few connections it can make (updates, the add-on catalogue, and features you turn on)
are listed in [PRIVACY.md](PRIVACY.md).

## Building

Windows 11 with the Rust toolchain (stable):

```
cargo test -p rf-app -p rf-win -p rf-core
cargo run -p rf-app --bin moon-explorer -- C:\some\folder
cargo build --release -p rf-app -p rf-dialog -p rf-shellguard -p rf-elevate -p rf-launcher
```

Try changes in a copy with its own settings, never on your real ones: set `RUSTYFILES_CONFIG_DIR` to an empty folder and
`RUSTYFILES_MULTI_INSTANCE=1`.

From Linux the Windows build can be type-checked with [cargo-xwin](https://github.com/rust-cross/cargo-xwin):

```
cargo xwin check --target x86_64-pc-windows-msvc --workspace --all-targets
```

The Mac app builds on a Mac with Xcode 26 and Rust: `macos/build.sh` makes `macos/build/moon-explorer.app`,
`macos/tools/make-dmg.sh` the disk image.

On Linux: `cargo run -p rf-app --bin moon-explorer`, and `packaging/linux/build-deb.sh`, `build-rpm.sh` and `build-appimage.sh` for the
packages. `crates/rf-mac` is a workspace of its own, outside the Windows one.

## Layout

| Folder | What it is |
|---|---|
| `crates/rf-app` | the interface (GPUI); the palette is in `src/theme.rs` |
| `crates/rf-win` | everything that talks to Windows (default file manager, shell, drives, copying) |
| `crates/rf-core`, `rf-archive`, `rf-convert` | the shared engine: history, archives, the converter |
| `crates/rf-dialog` | the Open/Save dialog DLL (off unless turned on in Settings) |
| `crates/rf-shellguard`, `rf-elevate`, `rf-launcher` | helpers: the shell guard, the elevated helper, the launcher |
| `macos/`, `crates/rf-mac` | the macOS app (AppKit, Swift) and its bridge to the Rust core (UniFFI) |
| `docs/releases` | release notes, one file per version |

## Releases

Raise `version` under `[workspace.package]` in `Cargo.toml`, add `docs/releases/v<version>.md`, merge, then run
Actions › Release › Run workflow on `main`. It builds x64, ARM64, the Mac app
and the Linux packages, packs them (Windows and the Mac with Velopack: Setup.exe, portable zip, update packages) and publishes the
release with the tag `v<version>`.

## License

MIT. Copyright (c) 2026 Özer Güzel (rustyfiles) and Luna (Moon Explorer). See [LICENSE](LICENSE).
