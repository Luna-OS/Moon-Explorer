#!/usr/bin/env python3
"""Draws Moon Explorer's own file and folder icons: crates/rf-app/assets/file-icons/*.svg and types.txt, and the list of them for
Rust, crates/rf-app/src/file_icons.rs.

    python3 tools/make_file_icons.py

Every icon is original artwork on a 64 x 64 canvas. A folder is lavender, as the moon; a file is a coloured sheet with a turned
corner and one bold white mark, so that the kind still reads at 16 px. Only plain shapes and linear gradients are used (no masks
and no filters): resvg draws them in the Windows and Linux app, AppKit in the Mac app. types.txt says which extension wears which
icon, for all of them.
"""

import pathlib
import sys

APP = pathlib.Path(__file__).resolve().parent.parent / "crates/rf-app"
OUT = APP / "assets/file-icons"

# ---------------------------------------------------------------------------------------------------------------- marks
# A mark is drawn around (0, 0) and fits in about 28 x 24.


def line(d, c="#fff", w=4.4, extra=""):
    return f'<path d="{d}" fill="none" stroke="{c}" stroke-width="{w:g}" stroke-linecap="round" stroke-linejoin="round"{extra}/>'


def fill(d, c="#fff", extra=""):
    return f'<path d="{d}" fill="{c}"{extra}/>'


def dot(x, y, r, c="#fff"):
    return f'<circle cx="{x:g}" cy="{y:g}" r="{r:g}" fill="{c}"/>'


# Letters as strokes in a box 0..1 by 0..1 (x, y down).
LETTERS = {
    "A": "M0 1L.5 0L1 1M.2 .66H.8",
    "B": "M0 0V1H.55A.27 .27 0 0 0 .55 .47H0H.5A.235 .235 0 0 0 .5 0Z",
    "C": "M1 .16C.85 .05 .7 0 .55 0C.2 0 0 .2 0 .5S.2 1 .55 1C.7 1 .85 .95 1 .84",
    "D": "M0 0V1H.42C.8 1 1 .8 1 .5S.8 0 .42 0Z",
    "F": "M.95 0H0V1M0 .5H.8",
    "G": "M1 .16C.85 .05 .7 0 .55 0C.2 0 0 .2 0 .5S.2 1 .55 1C.75 1 1 .95 1 .75V.55H.62",
    "H": "M0 0V1M1 0V1M0 .5H1",
    "J": "M.85 0V.7C.85 .9 .7 1 .45 1C.25 1 .08 .92 0 .78",
    "K": "M0 0V1M.95 0L.05 .58M.36 .4L1 1",
    "L": "M0 0V1H.9",
    "M": "M0 1V0L.5 .62L1 0V1",
    "O": "M.5 0C.15 0 0 .22 0 .5S.15 1 .5 1S1 .78 1 .5S.85 0 .5 0Z",
    "P": "M0 1V0H.55C1.12 0 1.12 .58 .55 .58H0",
    "R": "M0 1V0H.55C1.1 0 1.1 .54 .55 .54H0M.5 .54L1 1",
    "S": "M.95 .15C.8 .04 .65 0 .5 0C.2 0 .05 .12 .05 .27C.05 .62 .98 .4 .98 .73C.98 .9 .8 1 .5 1C.3 1 .12 .95 0 .84",
    "T": "M0 0H1M.5 0V1",
    "U": "M0 0V.62C0 .88 .2 1 .5 1S1 .88 1 .62V0",
    "V": "M0 0L.5 1L1 0",
    "W": "M0 0L.25 1L.5 .3L.75 1L1 0",
    "X": "M0 0L1 1M1 0L0 1",
    "Y": "M0 0L.5 .5L1 0M.5 .5V1",
    "#": "M.34 0L.18 1M.82 0L.66 1M0 .32H1M0 .68H1",
    "+": "M0 .5H1M.5 .12V.88",
}


def scale_path(d, sx, sy, dx, dy):
    """`d` (absolute commands with the letters' few shapes) scaled and moved: strokes keep their width that way."""
    import re

    out, tok = [], re.findall(r"[A-Za-z]|-?\d*\.?\d+", d)
    i = 0
    while i < len(tok):
        c = tok[i]
        i += 1
        n = {"M": 2, "L": 2, "H": 1, "V": 1, "C": 6, "S": 4, "A": 7, "Z": 0}[c]
        first = True
        while first or (n and i < len(tok) and not tok[i].isalpha()):
            v = [float(x) for x in tok[i : i + n]]
            i += n
            first = False
            if c == "H":
                v = [v[0] * sx + dx]
            elif c == "V":
                v = [v[0] * sy + dy]
            elif c == "A":
                v = [v[0] * sx, v[1] * sy, 0, int(v[3]), int(v[4]), v[5] * sx + dx, v[6] * sy + dy]
            else:
                v = [p * sx + dx if k % 2 == 0 else p * sy + dy for k, p in enumerate(v)]
            out.append(c + " ".join(f"{x:.2f}".rstrip("0").rstrip(".") for x in v))
            if n == 0:
                break
    return "".join(out)


def word(text):
    n = len(text)
    lw, h, gap, w = {1: (17, 20, 0, 5.4), 2: (11.4, 17, 7, 4.8), 3: (7.6, 14, 6, 4)}[n]
    total = n * lw + (n - 1) * gap
    return "".join(line(scale_path(LETTERS[ch], lw, h, -total / 2 + k * (lw + gap), -h / 2), w=w) for k, ch in enumerate(text))


MARKS = {
    "none": "",
    "lines": line("M-11 -8H11M-11 0H11M-11 8H3"),
    "letter": line("M-12 -9H1M-12 -1H12M-12 7H12") + fill("M6 -13H12.5A1.5 1.5 0 0 1 14 -11.5V-7A1.5 1.5 0 0 1 12.5 -5.5H6Z"),
    "grid": line("M-12.5 -10.5H12.5V10.5H-12.5ZM-12.5 -3.2H12.5M-12.5 3.8H12.5M-3 -3.2V10.5", w=3.6),
    "slides": line("M-13 -10.5H13V5.5H-13ZM0 5.5V11.5M-6 11.5H6", w=3.8) + fill("M-6.5 1.5V-2.5H-3V1.5ZM-1.7 1.5V-5H1.7V1.5ZM3 1.5V-7.3H6.5V1.5Z"),
    "picture": dot(7, -7.5, 4) + fill("M-14.5 10.5L-5 -4.5C-4.3 -5.6 -2.9 -5.6 -2.2 -4.5L3.2 4L5.6 .8C6.4 -.2 7.8 -.2 8.5 .8L14.5 10.5C15 11.6 14.4 12.5 13.2 12.5H-13.2C-14.4 12.5 -15 11.6 -14.5 10.5Z"),
    "play": fill("M-8 -10.6C-8 -12.8 -5.8 -14 -4 -12.8L11.4 -2.4C13 -1.3 13 1.3 11.4 2.4L-4 12.8C-5.8 14 -8 12.8 -8 10.6Z"),
    "note": line("M-5.5 8V-9L10 -12V5", w=4.4) + f'<ellipse cx="-9.6" cy="8.6" rx="5.4" ry="4.6" fill="#fff"/><ellipse cx="5.9" cy="5.6" rx="5.4" ry="4.6" fill="#fff"/>',
    "code": line("M-7.5 -8.5L-15 0L-7.5 8.5M7.5 -8.5L15 0L7.5 8.5M3 -11L-3 11", w=4.2),
    "tags": line("M-5 -9.5L-14 0L-5 9.5M5 -9.5L14 0L5 9.5", w=4.8),
    "braces": line("M-6 -12C-10 -12 -10.5 -10.5 -10.5 -7.5V-4C-10.5 -1.5 -11.5 0 -14 0C-11.5 0 -10.5 1.5 -10.5 4V7.5C-10.5 10.5 -10 12 -6 12M6 -12C10 -12 10.5 -10.5 10.5 -7.5V-4C10.5 -1.5 11.5 0 14 0C11.5 0 10.5 1.5 10.5 4V7.5C10.5 10.5 10 12 6 12", w=4.2) + dot(0, 0, 2.8),
    "prompt": line("M-12 -9L-3 0L-12 9M2 9.5H13", w=4.8),
    "sliders": line("M-13 -8H13M-13 1H13M-13 10H13", w=3.4) + dot(5, -8, 4.4) + dot(-6, 1, 4.4) + dot(3, 10, 4.4),
    "database": line("M-11 -8.5C-11 -11.4 -6 -13 0 -13S11 -11.4 11 -8.5S6 -4 0 -4S-11 -5.6 -11 -8.5ZM-11 -8.5V8.5C-11 11.4 -6 13 0 13S11 11.4 11 8.5V-8.5M-11 0C-11 2.9 -6 4.5 0 4.5S11 2.9 11 0", w=3.6),
    "box": line("M-12 -6L0 -13L12 -6V7L0 14L-12 7ZM-12 -6L0 1L12 -6M0 1V14", w=3.8),
    "window": line("M-13 -10.5H13V10.5H-13Z", w=4) + fill("M-13 -10.5H13V-3H-13Z"),
    "disc": line("M0 -13A13 13 0 1 0 0 13A13 13 0 1 0 0 -13Z", w=4) + dot(0, 0, 4.4),
    "type": line("M-14 9.5L-6.5 -10L1 9.5M-11.5 3.5H-1.5", w=4.2) + line("M13 0V9.5M13 4.8A4.4 4.8 0 1 0 4.2 4.8A4.4 4.8 0 1 0 13 4.8Z", w=3.8),
    "book": line("M0 -7.5C-3.5 -10.5 -8 -11 -14 -10.5V9C-8 8.5 -3.5 9 0 12C3.5 9 8 8.5 14 9V-10.5C8 -11 3.5 -10.5 0 -7.5ZM0 -7.5V12", w=3.8),
    "key": line("M-1 -1L10.5 10.5M5 5L9 1M9.6 9.6L13 6", w=4.4) + line("M-6 -12.5A6.5 6.5 0 1 0 -6 .5A6.5 6.5 0 1 0 -6 -12.5Z", w=4.4),
    "mail": line("M-14 -9.5H14V9.5H-14ZM-14 -8L0 3L14 -8", w=4),
    "calendar": line("M-12.5 -9H12.5V12H-12.5ZM-12.5 -2H12.5M-6 -13V-8M6 -13V-8", w=3.8),
    "pen": line("M-12 12L-9.5 3L5.5 -12L12 -5.5L-3 9.5Z", w=4) + line("M1.5 -8L8 -1.5", w=3.4),
    "cube": line("M-12 -6L0 -13L12 -6V7L0 14L-12 7ZM-12 -6L0 1L12 -6M0 1V14", w=3.8),
    "link": line("M-2 5L-5.5 8.5A5.8 5.8 0 0 1 -13.7 .3L-7.5 -5.9A5.8 5.8 0 0 1 .7 -5.9M2 -5L5.5 -8.5A5.8 5.8 0 0 1 13.7 -.3L7.5 5.9A5.8 5.8 0 0 1 -.7 5.9", w=4.4),
    "bolt": fill("M3 -14L-10 2.5H-1.5L-3 14L10 -2.5H1.5Z"),
    "subtitles": line("M-14 -9.5H14V9.5H-14ZM-8 4H-1M5 4H8M-8 -2.5H-5M1 -2.5H8", w=3.6),
    "down": line("M0 -13V6M-8.5 -2L0 6.5L8.5 -2M-11.5 13H11.5", w=4.6),
}

# --------------------------------------------------------------------------------------------------------------- shapes


def grad(name, top, bottom):
    return f'<linearGradient id="{name}" x1="0" y1="0" x2="0" y2="1"><stop offset="0" stop-color="{top}"/><stop offset="1" stop-color="{bottom}"/></linearGradient>'


def svg(defs, body):
    return f'<svg xmlns="http://www.w3.org/2000/svg" width="64" height="64" viewBox="0 0 64 64"><defs>{defs}</defs>{body}</svg>\n'


def sheet(top, bottom, corner, mark, dy=0.0, scale=1.0):
    """A sheet with a turned corner. `corner` is the light colour of the turned part."""
    page = "M17 4H36.5L54 21.5V53A7 7 0 0 1 47 60H17A7 7 0 0 1 10 53V11A7 7 0 0 1 17 4Z"
    fold = "M36.5 4L54 21.5H42.5A6 6 0 0 1 36.5 15.5Z"
    shade = "M36.5 15.5A6 6 0 0 0 42.5 21.5H54V24.5H42A8.5 8.5 0 0 1 33.5 16V4H36.5Z"
    body = f'<path d="{page}" fill="url(#p)"/>' + fill(shade, "#000", ' fill-opacity=".10"') + fill(fold, corner)
    # a thin light edge at the top, so that the sheet does not sink into a dark window
    body += '<path d="M11 13V11A6 6 0 0 1 17 5H33" fill="none" stroke="#fff" stroke-opacity=".35" stroke-width="1.4" stroke-linecap="round"/>'
    if mark:
        body += f'<g transform="translate(32 {39.5 + dy:g}) scale({scale:g})">{mark}</g>'
    return svg(grad("p", top, bottom), body)


FOLDER_BACK = "M5 17A7 7 0 0 1 12 10H22.6C24.6 10 26.4 10.8 27.8 12.2L30.4 14.8C31.2 15.6 32.2 16 33.4 16H52A7 7 0 0 1 59 23V47H5Z"
FOLDER_FRONT = "M5 28A7 7 0 0 1 12 21H52A7 7 0 0 1 59 28V47A7 7 0 0 1 52 54H12A7 7 0 0 1 5 47Z"


def folder(mark="", back=("#8f80ee", "#6f5fd8"), front=("#c9c0ff", "#9486f4"), ink="#4a3bb0"):
    body = f'<path d="{FOLDER_BACK}" fill="url(#b)"/><path d="{FOLDER_FRONT}" fill="url(#f)"/>'
    body += '<path d="M6 28A6 6 0 0 1 12 22H52A6 6 0 0 1 58 28" fill="none" stroke="#fff" stroke-opacity=".55" stroke-width="1.6" stroke-linecap="round"/>'
    if mark:
        body += f'<g transform="translate(32 38) scale(.8)">{mark.replace("#fff", ink)}</g>'
    return svg(grad("b", *back) + grad("f", *front), body)


FOLDER_MARKS = {
    "folder": "",
    "folder-desktop": line("M-14 -11H14V6H-14ZM0 6V12.5M-7 12.5H7", w=4.2),
    "folder-downloads": MARKS["down"],
    "folder-documents": MARKS["lines"],
    "folder-pictures": MARKS["picture"],
    "folder-music": MARKS["note"],
    "folder-videos": MARKS["play"],
    "folder-home": fill("M-1.6 -13.2C-.7 -14 .7 -14 1.6 -13.2L13.6 -2.8C15 -1.6 14.2 .6 12.3 .6H10.5V9.5A3 3 0 0 1 7.5 12.5H3.5V5.5A3.5 3.5 0 0 0 -3.5 5.5V12.5H-7.5A3 3 0 0 1 -10.5 9.5V.6H-12.3C-14.2 .6 -15 -1.6 -13.6 -2.8Z"),
    "folder-network": line("M0 -13A13 13 0 1 0 0 13A13 13 0 1 0 0 -13ZM-13 0H13M0 -13C-7.5 -5 -7.5 5 0 13C7.5 5 7.5 -5 0 -13", w=3.8),
    "folder-cloud": fill("M-8 10.5A7.2 7.2 0 0 1 -9.3 -3.8A10 10 0 0 1 9.6 -5A7.9 7.9 0 0 1 8.6 10.5Z"),
}


def drive(top, bottom, light, extra=""):
    """A disk lying flat: a lid and a front with a light."""
    body = '<path d="M14.6 15.6A7 7 0 0 1 21 11.5H43A7 7 0 0 1 49.4 15.6L58.4 35H5.6Z" fill="url(#l)"/>'
    body += '<path d="M5 38A6 6 0 0 1 11 32H53A6 6 0 0 1 59 38V46A7 7 0 0 1 52 53H12A7 7 0 0 1 5 46Z" fill="url(#d)"/>'
    body += '<path d="M6 38.5A5.5 5.5 0 0 1 11.5 33H52.5A5.5 5.5 0 0 1 58 38.5" fill="none" stroke="#fff" stroke-opacity=".5" stroke-width="1.5" stroke-linecap="round"/>'
    body += f'<circle cx="49.5" cy="43.5" r="3.4" fill="{light}"/>' + line("M14 43.5H32", "#fff", 3.6, ' stroke-opacity=".75"') + extra
    return svg(grad("l", "#e6e3f7", "#b9b3da") + grad("d", top, bottom), body)


def trash(full):
    body = ""
    if full:
        body += '<path d="M18 19L23 8.5L32 12L40 6L47 19Z" fill="#fff"/><path d="M27 19L32 12L40 6L47 19Z" fill="#d9d3fb"/>'
    body += '<path d="M12.5 23H51.5L48.3 53.6A7 7 0 0 1 41.4 60H22.6A7 7 0 0 1 15.7 53.6Z" fill="url(#t)"/>'
    body += '<rect x="8.5" y="16" width="47" height="8.5" rx="4.25" fill="url(#r)"/>'
    if not full:
        body += line("M25 15.5V11A3.5 3.5 0 0 1 28.5 7.5H35.5A3.5 3.5 0 0 1 39 11V15.5", "#8b86ab", 4)
    body += line("M25.5 33L26.8 50M38.5 33L37.2 50", "#fff", 4, ' stroke-opacity=".8"')
    return svg(grad("t", "#a9a4c9", "#77719c") + grad("r", "#c9c5e2", "#9b96bd"), body)


def places():
    out = {name: folder(mark) for name, mark in FOLDER_MARKS.items()}
    out["drive"] = drive("#8d86b8", "#625b8f", "#7fe3c6")
    out["drive-system"] = drive("#8f80ee", "#5b4bc4", "#7fe3c6")
    out["drive-usb"] = drive("#4fbfa2", "#2b8a74", "#eafff8")
    out["drive-optical"] = svg(
        grad("o", "#ece9ff", "#a99fe6"),
        '<circle cx="32" cy="32" r="27" fill="url(#o)"/><path d="M32 5A27 27 0 0 1 59 32H41A9 9 0 0 0 32 23Z" fill="#7fe3c6" fill-opacity=".55"/>'
        '<path d="M32 59A27 27 0 0 1 5 32H23A9 9 0 0 0 32 41Z" fill="#f3a6d3" fill-opacity=".5"/><circle cx="32" cy="32" r="10.5" fill="#6a5ec0"/><circle cx="32" cy="32" r="4.6" fill="#fff"/>',
    )
    rack = "".join(
        f'<rect x="8" y="{y}" width="48" height="21" rx="6" fill="url(#s)"/><circle cx="46" cy="{y + 10.5}" r="3.4" fill="#7fe3c6"/>' + line(f"M17 {y + 10.5}H32", w=3.8, extra=' stroke-opacity=".8"')
        for y in (9, 34)
    )
    out["server"] = svg(grad("s", "#7f8fe8", "#4d5cc0"), rack)
    out["terminal"] = svg(grad("k", "#3a2f73", "#15112f"), '<rect x="5" y="9" width="54" height="46" rx="10" fill="url(#k)"/><rect x="5.7" y="9.7" width="52.6" height="44.6" rx="9.3" fill="none" stroke="#b9aefb" stroke-opacity=".55" stroke-width="1.4"/>' + line("M16 23L25 32L16 41", "#7fe3c6", 5) + line("M31 42H45", "#fff", 5))
    out["trash"] = trash(False)
    out["trash-full"] = trash(True)
    return out


# ---------------------------------------------------------------------------------------------------------------- files
# icon: (top, bottom, turned corner, mark, extensions)

FILES = {
    "file": ("#b4b0cf", "#8580a8", "#e2dff2", MARKS["none"], ""),
    "text": ("#8fa3c8", "#5f749f", "#d3dded", MARKS["lines"], "txt log nfo asc text"),
    "markdown": ("#6f82ad", "#465a85", "#c8d2e6", word("MD"), "md markdown mdx rst adoc"),
    "pdf": ("#ff6b61", "#d92d3a", "#ffc9c4", word("PDF"), "pdf xps oxps"),
    "document": ("#5aa2ff", "#2467e0", "#c5defe", MARKS["letter"], "doc docx docm dot dotx odt ott rtf pages wpd wps udf"),
    "spreadsheet": ("#3fcf85", "#148a55", "#bdf0d5", MARKS["grid"], "xls xlsx xlsm xlsb xlt xltx ods ots csv tsv numbers"),
    "presentation": ("#ffa04d", "#e4641a", "#ffdcbd", MARKS["slides"], "ppt pptx pptm pps ppsx pot potx odp otp key"),
    "image": ("#47c9e8", "#1787c4", "#c3eefa", MARKS["picture"], "png jpg jpeg jpe jfif gif bmp webp tif tiff heic heif avif ico icns raw cr2 cr3 nef arw dng orf rw2 raf qoi jxl tga dds hdr exr"),
    "vector": ("#ffb443", "#e07c12", "#ffe3b8", MARKS["pen"], "svg svgz ai eps ps cdr sketch fig xd afdesign"),
    "design": ("#5f7bff", "#3340c9", "#cad3ff", MARKS["pen"], "psd psb afphoto xcf kra indd afpub clip"),
    "video": ("#c46bf5", "#8a2fd0", "#ebccfd", MARKS["play"], "mp4 mkv mov avi webm wmv m4v flv mpg mpeg 3gp ogv m2ts vob mts"),
    "subtitles": ("#a07be0", "#6a45b0", "#ded0f6", MARKS["subtitles"], "srt vtt ass ssa sub"),
    "audio": ("#ff6fa8", "#d42e74", "#ffcfe1", MARKS["note"], "mp3 flac wav m4a ogg oga opus aac wma aiff aif alac mid midi amr"),
    "archive": ("#d9a860", "#a5702c", "#f3dfbf", "zip", "zip rar 7z tar gz tgz bz2 tbz tbz2 xz txz zst tzst lz lzma lz4 cab arj lzh z cpio br"),
    "disk-image": ("#8f95b8", "#5d638a", "#d7dbec", MARKS["disc"], "iso img dmg vhd vhdx vmdk vdi qcow2 bin cue nrg toast"),
    "package": ("#c78b5a", "#8f5528", "#efd6c1", MARKS["box"], "deb rpm pkg msi msix appx apk ipa jar flatpak snap appinstaller crate whl gem nupkg vsix"),
    "app": ("#8472f5", "#4f3fc4", "#d6cffd", MARKS["window"], "exe com appimage desktop app run scr"),
    "code": ("#3fbcc9", "#187f95", "#c0edf1", MARKS["code"], "asm s vb vbs r jl dart scala clj ex exs erl hs ml fs pl pm zig nim v sol cr d pas groovy gradle vue svelte astro ipynb cmake mk makefile dockerfile diff patch"),
    "html": ("#ff8a5c", "#dd4b22", "#ffd6c6", MARKS["tags"], "html htm xhtml mhtml shtml"),
    "xml": ("#8bbf5a", "#54862a", "#dcefc8", MARKS["tags"], "xml xsl xslt xsd plist xaml rss kml gpx"),
    "css": ("#5b8cff", "#2f50d8", "#ccdaff", word("#"), "css scss sass less styl"),
    "json": ("#e8b339", "#b47c0c", "#f8e5b6", MARKS["braces"], "json jsonc json5 jsonl ndjson geojson webmanifest"),
    "python": ("#5595d4", "#27609c", "#f9dc74", word("PY"), "py pyw pyi pyx"),
    "rust": ("#d98459", "#9c4722", "#f4d3c2", word("RS"), "rs"),
    "javascript": ("#e9c62f", "#b8900a", "#fbefb4", word("JS"), "js mjs cjs jsx"),
    "typescript": ("#4b90dc", "#1f5fae", "#c6def6", word("TS"), "ts tsx cts"),
    "go": ("#45c5dd", "#118aa8", "#c2eef6", word("GO"), "go"),
    "c": ("#7c93d8", "#465aa8", "#d3dbf4", word("C"), "c h m"),
    "cpp": ("#6a7fe0", "#3845ab", "#cfd6f8", word("C+"), "cpp cc cxx hpp hh hxx mm ino"),
    "csharp": ("#a06bd6", "#6a339f", "#e2cff4", word("C#"), "cs csx csproj sln"),
    "java": ("#e5795c", "#ab3f26", "#f8d2c7", word("JV"), "java class"),
    "kotlin": ("#b06cf0", "#e0567a", "#e9d2fc", word("KT"), "kt kts"),
    "swift": ("#ff8b4e", "#e44a2c", "#ffd7c2", word("SW"), "swift"),
    "php": ("#8b93cf", "#565e9f", "#d8dbf0", word("PHP"), "php phtml"),
    "ruby": ("#ea5a62", "#a81f35", "#f9c9cc", word("RB"), "rb erb gemspec"),
    "lua": ("#5a76d6", "#2a3f9a", "#ccd6f6", word("LUA"), "lua"),
    "script": ("#7f77b8", "#474080", "#cfcaf0", MARKS["prompt"], "sh bash zsh fish ps1 psm1 bat cmd command awk"),
    "config": ("#93a0b0", "#5d6b7d", "#d9dfe6", MARKS["sliders"], "ini cfg conf config yaml yml toml env properties reg inf editorconfig gitignore gitattributes lock rc theme"),
    "database": ("#4fb8a0", "#1f7f6b", "#c3ebe1", MARKS["database"], "sql db sqlite sqlite3 db3 mdb accdb dbf parquet"),
    "font": ("#8c88a6", "#565273", "#d8d6e4", MARKS["type"], "ttf otf woff woff2 ttc eot fon"),
    "ebook": ("#49b59a", "#1d7a68", "#c1e9de", MARKS["book"], "epub mobi azw azw3 fb2 cbz cbr djvu chm"),
    "certificate": ("#d8b04a", "#9a7415", "#f4e6bd", MARKS["key"], "pem crt cer der p12 pfx pub gpg pgp sig kdbx ovpn"),
    "mail": ("#58a8ee", "#266fc2", "#c9e3fb", MARKS["mail"], "eml msg mbox vcf"),
    "calendar": ("#f3747c", "#c23746", "#fcd1d4", MARKS["calendar"], "ics ical"),
    "model": ("#59c1b4", "#23847b", "#c7ece7", MARKS["cube"], "stl obj fbx blend gltf glb 3mf step stp ply dae usdz dwg dxf"),
    "link": ("#7fa0f0", "#4666c8", "#d3defb", MARKS["link"], "url lnk webloc website torrent magnet"),
    "system": ("#8a8fa3", "#555a70", "#d5d8e2", MARKS["bolt"], "dll sys so dylib a lib o ko drv ocx efi"),
}


def archive(top, bottom, corner):
    """The zipper runs down the sheet and ends in its slider."""
    teeth = "".join(f'<rect x="{26.4 if k % 2 == 0 else 32}" y="{6 + k * 5}" width="5.6" height="5" rx="1.2" fill="#fff" fill-opacity=".92"/>' for k in range(6))
    slider = '<rect x="24.5" y="37" width="15" height="17" rx="5" fill="#fff"/><rect x="29.4" y="45.2" width="5.2" height="4.6" rx="2" fill="' + bottom + '"/>'
    return sheet(top, bottom, corner, "").replace("</svg>", teeth + slider + "</svg>")


def main():
    OUT.mkdir(parents=True, exist_ok=True)
    icons = places()
    types, seen = [], {}
    for name, (top, bottom, corner, mark, exts) in FILES.items():
        icons[name] = archive(top, bottom, corner) if mark == "zip" else sheet(top, bottom, corner, mark)
        exts = exts.split()
        for e in exts:
            if e in seen:
                sys.exit(f"{e} is both {seen[e]} and {name}")
            seen[e] = name
        if exts:
            types.append(f"{name}: {' '.join(exts)}\n")
    for old in OUT.glob("*.svg"):
        old.unlink()
    for name, text in icons.items():
        (OUT / f"{name}.svg").write_text(text, encoding="utf-8", newline="\n")
    (OUT / "types.txt").write_text("# Made by tools/make_file_icons.py: which icon a file extension wears.\n" + "".join(types), encoding="utf-8", newline="\n")
    rows = "".join(f'    ("{name}", include_bytes!("../assets/file-icons/{name}.svg")),\n' for name in sorted(icons))
    (APP / "src/file_icons.rs").write_text(
        "//! Moon Explorer's own file and folder icons. Made by tools/make_file_icons.py: change them there.\n\n"
        "/// Each icon's name and its SVG, sorted by name.\n"
        f"pub const ICONS: &[(&str, &[u8])] = &[\n{rows}];\n\n"
        "/// Which icon a file extension wears: lines of `icon: ext ext ...`, `#` starts a comment.\n"
        'pub const TYPES: &str = include_str!("../assets/file-icons/types.txt");\n',
        encoding="utf-8",
        newline="\n",
    )
    print(f"{len(icons)} icons, {len(seen)} extensions")


if __name__ == "__main__":
    main()
