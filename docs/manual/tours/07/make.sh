#!/usr/bin/env bash
# Makes the pictures of chapter 7 (menus and tools).
#   RVOX=path/to/rvox.exe RAW=some/scratch/folder bash docs/manual/tours/07/make.sh
set -e
RVOX=${RVOX:-rvox}
RAW=${RAW:-out/tour07}
OUT=docs/manual/img/07
T=docs/manual/tours/07
IT="python docs/manual/tours/03/imgtool.py"
mkdir -p "$RAW" "$OUT"
"$RVOX" --tour $T/menus.tour --tour-out "$RAW"
cp $T/specs/*.json "$RAW/"
$IT crop "$RAW/e-dialog-full.png" "$RAW/e-dialog.png" 545 372 1055 545
$IT crop "$RAW/m-cache-confirm.png" "$RAW/m-cache-confirm-c.png" 560 380 1042 556
$IT crop "$RAW/w-help.png" "$RAW/w-help-c.png" 0 0 460 780
$IT crop "$RAW/w-log.png" "$RAW/w-log-c.png" 17 84 715 316
for f in "$RAW"/v-*.png; do $IT crop "$f" "${f%.png}.c.png" 205 0 965 632; done
$IT sheet "$RAW/views.png" 4 340 "$RAW"/v-{front,back,left,right,top,bottom,iso,slice}.c.png
$IT shrink "$RAW/views.png" "$OUT/views.jpg" 1400 jpg
for f in j-persp j-ortho; do $IT crop "$RAW/$f.png" "$RAW/$f.c.png" 205 0 965 632; done
"$RVOX" compose "$RAW/j-persp.c.png" "$RAW/j-ortho.c.png" --labels Perspective Orthographic --arrow --out "$OUT/projection.png"
"$RVOX" compose "$RAW/s-with.png" "$RAW/s-without.png" --labels "Side panel and timeline shown" "Both hidden" --arrow --out "$RAW/panels.png"
$IT shrink "$RAW/panels.png" "$OUT/panels.jpg" 1400 jpg
ann() { "$RVOX" annotate "$RAW/$2.png" --spec "$RAW/$1.json" --out "$OUT/$3"; }
ann menu-bar m-bar menu-bar.png
# the open menus are plain pictures: the item names are in the picture, the manual lists them in a table
for n in file recent export-volume view views projection tools help; do cp "$RAW/m-$n.png" "$OUT/menu-$n.png"; done
cp "$RAW/w-diag.png" "$OUT/diagnostics.png"
cp "$RAW/w-log-c.png" "$OUT/log-window.png"
cp "$RAW/w-help-c.png" "$OUT/mouse-controls.png"
cp "$RAW/w-about.png" "$OUT/about.png"
ann error e-dialog error-dialog.png
ann cache-confirm m-cache-confirm-c menu-clear-cache.png
