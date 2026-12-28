#!/usr/bin/env python3
"""Brings a newer rustyfiles (https://github.com/gelenmedya/rustyfiles, MIT) into Moon Explorer.

Moon Explorer is rustyfiles, renamed, plus our own changes. To take a newer rustyfiles without losing those changes, both the
rustyfiles we stand on (tools/upstream.json) and the new one are renamed the same way, and only the difference between the two is
merged into our tree, with git's ordinary three-way merge. What both sides changed comes out as a merge conflict to solve by hand.

    git clone https://github.com/gelenmedya/rustyfiles ../rustyfiles
    python3 tools/upstream_sync.py ../rustyfiles v1.3.2      # merges into the working tree, nothing is committed
    git status                                               # solve the conflicts, then check (CLAUDE.md) and commit

    python3 tools/upstream_sync.py ../rustyfiles --review    # after the merge: every line of code upstream has and we do not

Read that list: each line must be missing on purpose (a colour, the name, a link of theirs). One that is not was lost in a conflict.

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
    # our own "What's new" pages
    r"|crates/rf-app/whats_new/"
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
    # (upstream's own community: links we do not carry, kept as they are so that a merge shows them)
    ("discord.gg/rustyfiles", "discord.gg/K2banZ36zJ"),
]

WORD = re.compile(r"(?<![A-Za-z0-9])rustyfiles(?![A-Za-z0-9])")
TECH_PREV = set("\\/-.=_%@#$")
TECH_NEXT = set("-_=\\/@#$")
# a program's name after these, though a space stands before it
TECH_BEFORE = re.compile(r"(--bin|Get-Process|Source\d+:)\s+$")


def replacement(text, i):
    end = i + len("rustyfiles")
    prev = text[i - 1] if i > 0 else ""
    nxt = text[end] if end < len(text) else ""
    after = text[end + 1] if end + 1 < len(text) else ""
    if prev == "_" or nxt == "_" or (nxt == ":" and after == ":"):
        return "moon_explorer"
    # (a macro's module name on a line of its own, `gpui::actions!(\n    rustyfiles,`)
    line = text[text.rfind("\n", 0, i) + 1 : i]
    if not line.strip() and text[end : end + 2] == ",\n":
        return "moon_explorer"
    if prev in TECH_PREV or nxt in TECH_NEXT or TECH_BEFORE.search(line):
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


# Languages that add a bare s to a name that owns something ("Moon Explorers Fenster"), where English writes 's.
BARE_S = {"da", "da-DK", "de", "de-DE", "nb", "nb-NO", "sv", "sv-SE"}


def rebrand_translation(text, language):
    """As `rebrand`, for a translation: many languages hang their case endings on the name ("rustyfilesin", "rustyfilesa")."""
    text = rebrand(re.sub(r"(?<![A-Za-z0-9/.])rustyfiles(?=[^\W\d_])", "Moon Explorer", text))
    return re.sub(r"Moon Explorer's\b", "Moon Explorers", text) if language in BARE_S else text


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
        language = name[:-5]
        data = {remap.get(k, k): (rebrand_translation(v, language) if isinstance(v, str) else v) for k, v in json.loads(raw).items()}
        with open(path, "w", encoding="utf-8", newline="") as f:
            f.write(dump_like(raw, data))


def rebrand_mac_language(path):
    """The Mac app's translations: English text -> translation, one pair a line."""
    with open(path, encoding="utf-8", newline="") as f:
        data = json.load(f)
    language = os.path.basename(path)[:-5]
    write_mac_language(path, {rebrand(k): rebrand_translation(v, language) for k, v in data.items()})


def write_mac_language(path, data):
    lines = (f"{json.dumps(k, ensure_ascii=False)}: {json.dumps(v, ensure_ascii=False)}" for k, v in data.items())
    with open(path, "w", encoding="utf-8", newline="") as f:
        f.write("{\n" + ",\n".join(lines) + "\n}")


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
            elif rel.startswith("macos/Localization/") and rel.endswith(".json"):
                rebrand_mac_language(path)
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


def merge_pairs(base, ours, theirs):
    """Three-way merge of two dictionaries: theirs, with every pair we added, changed or removed since the base."""
    out = dict(theirs)
    for k, v in ours.items():
        if base.get(k) != v:
            out[k] = v
    for k in base:
        if k not in ours:
            out.pop(k, None)
    return out


def solve_translations(path):
    """The translation files are lists of pairs: both sides adding lines at the end is no conflict. False: not such a file."""
    if path == "crates/rf-app/src/i18n_en.rs":
        with open(os.path.join(ROOT, path), encoding="utf-8", newline="") as f:
            text = f.read()
        key = re.compile(r'^    \("((?:[^"\\]|\\.)*)",', re.M)

        def both(m):
            if m["base"].strip():
                return m[0]
            have = set(key.findall(text[: m.start()] + m["theirs"] + text[m.end():]))
            ours = [l for l in m["ours"].splitlines(True) if not ((k := key.match(l)) and k[1] in have)]
            return "".join(ours) + m["theirs"]

        text = re.sub(r"<<<<<<< .*\n(?P<ours>(?:.*\n)*?)\|{7} .*\n(?P<base>(?:.*\n)*?)=======\n(?P<theirs>(?:.*\n)*?)>>>>>>> .*\n", both, text)
        with open(os.path.join(ROOT, path), "w", encoding="utf-8", newline="") as f:
            f.write(text)
        return "<<<<<<<" not in text
    mac = path.startswith("macos/Localization/")
    if not (mac or path.startswith("crates/rf-app/locales/")) or not path.endswith(".json"):
        return False
    base, ours, theirs = (json.loads(git("show", f":{n}:{path}")) for n in (1, 2, 3))
    full = os.path.join(ROOT, path)
    if mac:
        write_mac_language(full, merge_pairs(base, ours, theirs))
        return True
    if isinstance(theirs, list):
        by_id = [{e["id"]: e for e in side} for side in (base, ours, theirs)]
        merged = list(merge_pairs(*by_id).values())
    else:
        merged = merge_pairs(base, ours, theirs)
    with open(full, "w", encoding="utf-8", newline="") as f:
        f.write(dump_like(git("show", f":3:{path}") + "\n", merged))
    return True


def newest_stable(upstream):
    tags = git("tag", "--sort=-v:refname", cwd=upstream).split()
    return next(t for t in tags if re.fullmatch(r"v\d+\.\d+\.\d+", t))


def review(upstream, commit):
    work = tempfile.mkdtemp(prefix="upstream-sync-")
    try:
        tree = renamed_tree(upstream, commit, work)
    finally:
        shutil.rmtree(work, ignore_errors=True)
    diff = git("diff", "-U0", tree, "--", "crates/*.rs", "macos/*.swift", ":!crates/*/examples/*", ":!crates/rf-app/src/i18n_en.rs")
    file = None
    for line in diff.split("\n"):
        if line.startswith("+++ "):
            file = line[6:]
        elif line.startswith("-") and not line.startswith("---") and line[1:].strip() and not line[1:].lstrip().startswith("//"):
            if file:
                print(f"\n{file}")
                file = None
            print(f"  {line[1:]}"[:200])


def main():
    if len(sys.argv) < 2:
        sys.exit(__doc__)
    upstream = os.path.abspath(sys.argv[1])
    with open(STATE, encoding="utf-8") as f:
        state = json.load(f)
    if "--review" in sys.argv:
        review(upstream, state["commit"])
        return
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
    conflicts = [c for c in git("diff", "--name-only", "--diff-filter=U").split("\n") if c]
    for path in list(conflicts):
        if solve_translations(path):
            git("add", path)
            conflicts.remove(path)
    if merged.returncode and not conflicts:
        print("merged (only translations met, solved pair by pair)")
    else:
        print("\n".join([f"{len(conflicts)} file(s) with conflicts:", *conflicts]) if conflicts else "merged without conflicts")


if __name__ == "__main__":
    main()
