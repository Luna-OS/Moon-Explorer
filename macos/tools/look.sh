#!/bin/bash
# Pictures of the built app, to be looked at where nobody sits before the Mac (ci.yml keeps them): a folder with one file of many
# kinds in it and a PDF in the preview pane, and Home.
#   [APP=an.app] macos/tools/look.sh [out dir]        after macos/build.sh or macos/tools/release.sh
set -euo pipefail
cd "$(dirname "$0")/../.."
OUT="${1:-macos/build/look}"
BIN="${APP:-macos/build/moon-explorer.app}/Contents/MacOS/RustyFiles"
mkdir -p "$OUT"
OUT="$(cd "$OUT" && pwd)"
DEMO="$(mktemp -d)/Files"
mkdir -p "$DEMO/Folder"
# (the PDF is the first file, so that its row is the one after the folder's)
python3 - "$DEMO/A report.pdf" <<'PY'
import sys
pages = 3
objs = ["<< /Type /Catalog /Pages 2 0 R >>",
        "<< /Type /Pages /Kids [%s] /Count %d >>" % (" ".join("%d 0 R" % (4 + 2 * i) for i in range(pages)), pages),
        "<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica-Bold >>"]
for i in range(pages):
    text = "0.31 0.25 0.77 rg 60 700 475 60 re f BT /F1 36 Tf 60 620 Td 0 g (Page %d of the report) Tj ET" % (i + 1)
    objs.append("<< /Type /Page /Parent 2 0 R /MediaBox [0 0 595 842] /Resources << /Font << /F1 3 0 R >> >> /Contents %d 0 R >>" % (5 + 2 * i))
    objs.append("<< /Length %d >>\nstream\n%s\nendstream" % (len(text), text))
out, at = "%PDF-1.4\n", []
for i, o in enumerate(objs):
    at.append(len(out))
    out += "%d 0 obj\n%s\nendobj\n" % (i + 1, o)
xref = len(out)
out += "xref\n0 %d\n0000000000 65535 f \n" % (len(objs) + 1) + "".join("%010d 00000 n \n" % a for a in at)
out += "trailer\n<< /Size %d /Root 1 0 R >>\nstartxref\n%d\n%%%%EOF\n" % (len(objs) + 1, xref)
open(sys.argv[1], "w").write(out)
PY
for f in Letter.docx Table.xlsx Slides.pptx Notes.txt Readme.md Song.mp3 Film.mp4 Backup.zip Disk.dmg main.rs app.py index.html data.json setup.sh settings.yaml unknown.qqq; do
    echo x > "$DEMO/$f"
done
# a picture that does not come within a minute is a failure, not a job that hangs
shot() {
    local name="$1"; shift
    env RF_NOFERRY=1 RF_SNAPSHOT="$OUT/$name.png" RF_SNAPSHOT_DELAY=14 "$@" "$BIN" &
    local pid=$!
    # (the app's own picture lacks what macOS draws outside the app's layers, a PDF's pages among it: the screen has it)
    sleep 12
    screencapture -x "$OUT/$name-screen.png" || true
    for _ in $(seq 60); do kill -0 "$pid" 2>/dev/null || break; sleep 1; done
    # still there: what it is busy with, and what stands on the screen
    if kill -0 "$pid" 2>/dev/null; then
        sample "$pid" 2 -file "$OUT/$name-hang.txt" >/dev/null 2>&1 || true
        screencapture -x "$OUT/$name-hang.png" || true
    fi
    kill "$pid" 2>/dev/null || true
    [ -s "$OUT/$name.png" ] || { echo "no picture of $name" >&2; exit 1; }
}
shot files RF_START="$DEMO" RF_DEMO_PREVIEW=1
shot home RF_START="$HOME"
ls -la "$OUT"
