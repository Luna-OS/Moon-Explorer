# Moon Explorer – instructions for agents

Moon Explorer is a native Rust file manager for Windows, macOS and Linux, built on
[rustyfiles](https://github.com/gelenmedya/rustyfiles) (MIT) with the Moon look. See README.md for the
layout.

## Language: English

Everything we write in this repository is in **English**, even when a request is written in German (or
any other language): code comments, identifiers, log messages, test names, docs, commit messages, PR
titles and descriptions. If a task hands you a non-English UI label, translate it.

One exception comes from upstream and stays: the translation system is keyed by **Turkish** text.
Interface texts are written as `t!("Türkçe metin")`, with the English in `crates/rf-app/src/i18n_en.rs`
(the key is the Turkish text, its id the FNV-1a 32 hash in `crates/rf-app/locales/_source.json`). For a
new text, add both the Turkish key and the English, then run `python scripts/i18n_source.py`. If you do
not know Turkish, put the English in both places. Do not hand-edit `crates/rf-app/locales/*.json` ids.

## Upstream code

- Keep the upstream structure and style: do not reformat files (`cargo fmt` is not used in this tree)
  and do not rename crates or modules.
- Keep the MIT notice of rustyfiles in LICENSE and the "Based on rustyfiles" credit (README, About page).
- The donation strip (`installer::DONATE_STRIP`) stays off: its messages speak as the upstream author.
- Nothing may wait on the interface thread: disk, shell and network calls run on a background executor.

## File and folder icons

The Moon icons (`crates/rf-app/assets/file-icons`, `src/file_icons.rs`) are made by `python3 tools/make_file_icons.py`, for all three
systems: change that script and run it, never the files. `types.txt` there says which extension wears which icon.

## Staying current with rustyfiles

`tools/upstream.json` names the rustyfiles version we stand on. To take a newer one, never copy files over: run

```sh
git clone https://github.com/gelenmedya/rustyfiles ../rustyfiles     # or fetch its tags
python3 tools/upstream_sync.py ../rustyfiles                          # the newest stable tag, merged into the working tree
```

on a clean branch, solve the conflicts it lists (our side matters in `theme.rs`, `icon_theme.rs`, `Theme.swift`, `PreviewPane.swift`, `update_splash.rs`, `sevenzip.rs`, the
About page and the archive dialog), then run it again with `--review` and account for every line it lists (a call lost in
a conflict still compiles), try the Linux app on a virtual screen, and look for what the merge cannot see: greys painted beside the Moon palette, links to
upstream's own site or community, a beta switch, new release files. Take stable tags only, never a beta.

## Checks before a pull request

There is no Windows machine in a cloud session, so check what you can:

```sh
cargo xwin check --target x86_64-pc-windows-msvc --workspace --all-targets
cargo check -p rf-app --target x86_64-unknown-linux-gnu       # (its tests build here too; about 100 need Windows paths or the Dock and fail)
cargo test --locked -p rf-core -p rf-archive --target x86_64-unknown-linux-gnu
python scripts/i18n_check.py
python scripts/i18n_source.py --check
```

The CI workflow runs `cargo test --workspace` and the release build on Windows for every pull request.
Some rf-convert tests use Windows paths and only pass on Windows.
