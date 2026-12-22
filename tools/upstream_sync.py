#!/usr/bin/env python3
"""Brings a newer rustyfiles (https://github.com/gelenmedya/rustyfiles, MIT) into Moon Explorer.

Moon Explorer is rustyfiles, renamed, plus our own changes. To take a newer rustyfiles without losing those changes, both the
rustyfiles we stand on (tools/upstream.json) and the new one are renamed the same way, and only the difference between the two is
merged into our tree, with git's ordinary three-way merge. What both sides changed comes out as a merge conflict to solve by hand.

    git clone https://github.com/gelenmedya/rustyfiles ../rustyfiles
    python3 tools/upstream_sync.py ../rustyfiles v1.3.2      # merges into the working tree, nothing is committed
    git status                                               # solve the conflicts, then check (CLAUDE.md) and commit

Without a version, the newest stable tag (no beta) is taken. tools/upstream.json is set to the new commit.

How a name is written after the renaming depends on where it stands:
  * in prose (interface texts, comments, docs)   rustyfiles   -> Moon Explorer
  * in a technical name (exe, folder, pipe)      rustyfiles   -> moon-explorer
  * where an identifier is needed (a::b, a_b)    rustyfiles   -> moon_explorer
The ids of the translations are hashes of their Turkish text, so they are computed again in every locale file.
"""

import json
import os
import re
import shutil
import subprocess
import sys
import tempfile

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
STATE = os.path.join(ROOT, "tools", "upstream.json")

TEXT_EXT = {
    ".rs", ".toml", ".json", ".md", ".yml", ".yaml", ".ps1", ".py", ".html", ".xml", ".rc", ".txt", ".svg", ".manifest", ".nsi",
    ".sh", ".cmd", ".bat", ".css", ".js", ".swift", ".plist", ".entitlements", ".h", ".c", ".modulemap", ".desktop", ".spec",
}
TEXT_NAMES = {".gitignore", ".gitattributes", "copyright"}

# Upstream's own project files (its CI, site, store packages, contribution rules), and the files that are ours to write: left alone.
NOT_TAKEN = re.compile(
    r"^(\.github/|\.signpath/|packaging/msix/|docs/readme/|docs/forum/|tools/splash/|scripts/msix-pack\.ps1$|scripts/vpk-sign\.ps1$"
    r"|AGENTS\.md$|CLAUDE\.md$|CONTRIBUTING\.md$|SECURITY\.md$|README(\.[\w-]+)?\.md$|LICENSE$|addons\.json$|\.gitignore$"
    # our own icon, splash and wordmark
    r"|crates/rf-app/assets/(rustyfiles[\w.-]*|splash[\w.-]*)$|macos/tools/release\.sh$|macos/tools/make-dmg\.sh$)"
)

URLS = [
    ("https://api.github.com/repos/gelenmedya/rustyfiles", "https://api.github.com/repos/Luna-OS/Moon-Explorer"),
    ("https://raw.githubusercontent.com/gelenmedya/rustyfiles", "https://raw.githubusercontent.com/Luna-OS/Moon-Explorer"),
    ("https://github.com/gelenmedya/rustyfiles", "https://github.com/Luna-OS/Moon-Explorer"),
    ("github.com/gelenmedya/rustyfiles", "github.com/Luna-OS/Moon-Explorer"),
    ("gelenmedya/rustyfiles", "Luna-OS/Moon-Explorer"),
    ("https://rustyfiles.com", "https://github.com/Luna-OS/Moon-Explorer"),
]

WORD = re.compile(r"(?<![A-Za-z0-9])rustyfiles(?![A-Za-z0-9])")
TECH_PREV = set("\\/-.=_%@#$")
TECH_NEXT = set("-_=\\/@#$")


def replacement(text, i):
    end = i + len("rustyfiles")
    prev = text[i - 1] if i > 0 else ""
    nxt = text[end] if end < len(text) else ""
    after = text[end + 1] if end + 1 < len(text) else ""
    if prev == "_" or nxt == "_" or (nxt == ":" and after == ":"):
        return "moon_explorer"
    if prev in TECH_PREV or nxt in TECH_NEXT:
        return "moon-explorer"
    if nxt and nxt in ".:" and after and (after.isalnum() or after in "\\/"):
        return "moon-explorer"
    if prev == '"' and nxt == '"':
        return "moon-explorer"
    return "Moon Explorer"


def rebrand(text):
    for old, new in URLS:
        text = text.replace(old, new)
    text = WORD.sub(lambda m: replacement(m.string, m.start()), text)
    # rustyfiles' -> Moon Explorer's (the old name ended in an s)
    return re.sub(r"Moon Explorer' (?=\w)", "Moon Explorer's ", text)


def rename_path(path):
    if path.startswith("macos/Sources/RustyFiles/"):
        return path
    return path.replace("rustyfiles", "moon-explorer")


def fnv1a32(s):
    h = 0x811C9DC5
    for b in s.encode("utf-8"):
        h = ((h ^ b) * 0x01000193) & 0xFFFFFFFF
    return f"{h:08x}"


def is_text(path):
    name = os.path.basename(path)
    return os.path.splitext(name)[1].lower() in TEXT_EXT or name in TEXT_NAMES


def dump_like(raw, value):
    indent = 1 if re.match(r"[\[{]\r?\n [^ ]", raw) else 2
    return json.dumps(value, ensure_ascii=False, indent=indent) + ("\n" if raw.endswith("\n") else "")


def rebrand_locales(folder):
    """The translations: the source list first, then the id of every key that changed, in every language."""
    source = os.path.join(folder, "_source.json")
    if not os.path.isfile(source):
        return
    with open(source, encoding="utf-8", newline="") as f:
        raw = f.read()
    remap, entries = {}, []
    for e in json.loads(raw):
        new = {k: (rebrand(v) if k in ("key", "tr", "en") and isinstance(v, str) else v) for k, v in e.items()}
        if new["key"] != e["key"]:
            new["id"] = fnv1a32(new["key"])
            remap[e["id"]] = new["id"]
        entries.append(new)
    with open(source, "w", encoding="utf-8", newline="") as f:
        f.write(dump_like(raw, entries))
    for name in sorted(os.listdir(folder)):
        if not name.endswith(".json") or name == "_source.json":
            continue
        path = os.path.join(folder, name)
        with open(path, encoding="utf-8", newline="") as f:
            raw = f.read()
        data = {remap.get(k, k): (rebrand(v) if isinstance(v, str) else v) for k, v in json.loads(raw).items()}
        with open(path, "w", encoding="utf-8", newline="") as f:
            f.write(dump_like(raw, data))


def git(*args, cwd=ROOT, env=None, data=None):
    r = subprocess.run(["git", *args], cwd=cwd, input=data, stdout=subprocess.PIPE, env={**os.environ, **(env or {})}, check=True)
    return r.stdout.decode().strip()


def renamed_tree(upstream, commit, work):
    """Upstream's files at `commit`, renamed, as a git tree in our repository."""
    folder = os.path.join(work, commit[:12])
    os.makedirs(folder)
    archive = subprocess.Popen(["git", "archive", commit], cwd=upstream, stdout=subprocess.PIPE)
    subprocess.run(["tar", "-x", "-C", folder], stdin=archive.stdout, check=True)
    if archive.wait() != 0:
        sys.exit(f"git archive {commit} failed in {upstream}")
    locales = None
    for here, dirs, files in os.walk(folder):
        for name in files:
            path = os.path.join(here, name)
            rel = os.path.relpath(path, folder).replace(os.sep, "/")
            if NOT_TAKEN.search(rel):
                os.remove(path)
                continue
            if os.path.islink(path):
                continue
            if here.endswith(os.path.join("rf-app", "locales")):
                locales = here
            elif is_text(rel):
                try:
                    with open(path, encoding="utf-8", newline="") as f:
                        text = f.read()
                except UnicodeDecodeError:
                    text = None
                if text is not None and (new := rebrand(text)) != text:
                    with open(path, "w", encoding="utf-8", newline="") as f:
                        f.write(new)
            to = os.path.join(folder, rename_path(rel))
            if to != path:
                os.makedirs(os.path.dirname(to), exist_ok=True)
                os.rename(path, to)
    if locales:
        rebrand_locales(locales)
    index = {"GIT_INDEX_FILE": os.path.join(work, commit[:12] + ".index"), "GIT_WORK_TREE": folder}
    git_dir = {"GIT_DIR": git("rev-parse", "--absolute-git-dir")}
    git("-c", "core.autocrlf=false", "add", "-A", "-f", ".", cwd=folder, env={**index, **git_dir})
    return git("write-tree", cwd=folder, env={**index, **git_dir})


def newest_stable(upstream):
    tags = git("tag", "--sort=-v:refname", cwd=upstream).split()
    return next(t for t in tags if re.fullmatch(r"v\d+\.\d+\.\d+", t))


def main():
    if len(sys.argv) < 2:
        sys.exit(__doc__)
    upstream = os.path.abspath(sys.argv[1])
    with open(STATE, encoding="utf-8") as f:
        state = json.load(f)
    ref = sys.argv[2] if len(sys.argv) > 2 else newest_stable(upstream)
    new = git("rev-parse", ref + "^{commit}", cwd=upstream)
    if new == state["commit"]:
        print(f"already on {ref} ({new[:8]})")
        return
    if git("status", "--porcelain", "--untracked-files=no"):
        sys.exit("the working tree has changes: commit them first")
    who = {k: v for n in ("AUTHOR", "COMMITTER") for k, v in ((f"GIT_{n}_NAME", "upstream-sync"), (f"GIT_{n}_EMAIL", "sync@localhost"))}
    work = tempfile.mkdtemp(prefix="upstream-sync-")
    try:
        before = git("commit-tree", renamed_tree(upstream, state["commit"], work), "-m", "rustyfiles before", env=who)
        after = git("commit-tree", renamed_tree(upstream, new, work), "-p", before, "-m", f"rustyfiles {ref}", env=who)
    finally:
        shutil.rmtree(work, ignore_errors=True)
    print(f"merging {state['version']} ({state['commit'][:8]}) -> {ref} ({new[:8]}) as {after[:12]}")
    merged = subprocess.run(["git", "-c", "merge.renameLimit=20000", "-c", "merge.conflictStyle=zdiff3", "cherry-pick", "--no-commit", after], cwd=ROOT)
    state.update(version=ref, commit=new)
    with open(STATE, "w", encoding="utf-8") as f:
        f.write(json.dumps(state, indent=2) + "\n")
    conflicts = git("diff", "--name-only", "--diff-filter=U").split("\n")
    print(f"{len([c for c in conflicts if c])} file(s) with conflicts" if merged.returncode else "merged without conflicts")


if __name__ == "__main__":
    main()
