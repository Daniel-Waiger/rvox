#!/usr/bin/env bash
# Makes the pictures of chapter 4 (flight recorder and export).
#   RVOX=path/to/rvox.exe RAW=some/scratch/folder bash docs/manual/tours/04/make.sh
set -e
RVOX=${RVOX:-rvox}
RAW=${RAW:-out/tour04}
OUT=docs/manual/img/04
T=docs/manual/tours/04
IT="python docs/manual/tours/03/imgtool.py"
mkdir -p "$RAW" "$OUT"
"$RVOX" --tour $T/flight.tour --tour-out "$RAW"
cp $T/specs/*.json "$RAW/"
for f in "$RAW"/k-?.png "$RAW"/c-?.png "$RAW"/t-?.png; do
  $IT crop "$f" "${f%.png}.c.png" 205 0 965 632
done
$IT sheet "$RAW/path.png" 3 450 "$RAW"/k-{0,1,2,3,4}.c.png
$IT shrink "$RAW/path.png" "$OUT/flight-path.jpg" 1400 jpg
$IT sheet "$RAW/clip.png" 3 450 "$RAW"/c-{0,1,2}.c.png
$IT shrink "$RAW/clip.png" "$OUT/flight-clip.jpg" 1400 jpg
$IT sheet "$RAW/turn.png" 2 450 "$RAW"/t-{0,1,2,3}.c.png
$IT shrink "$RAW/turn.png" "$OUT/flight-turntable.jpg" 1400 jpg
"$RVOX" compose "$RAW/o-with.png" "$RAW/o-without.png" --labels "Overlays on" "Overlays off" --arrow --out "$OUT/export-overlays-pair.png"
# a real export from the command line (all overlays are burnt in)
"$RVOX" render "${RVOX_EXAMPLE_DATA:?set RVOX_EXAMPLE_DATA to the folder of the example dataset}" --out "$RAW/export-real.png" --size 1000x640 --preset Bone --view iso
ann() { "$RVOX" annotate "$RAW/$2.png" --spec "$RAW/$1.json" --out "$OUT/$3"; }
$IT crop "$RAW/r-selected.png" "$RAW/r-selected.c.png" 0 0 800 214
$IT crop "$RAW/r-empty.png" "$RAW/r-empty.c.png" 0 0 800 214
ann flight-panel r-selected.c flight-panel.png
ann export-movie x-movie export-window-movie.png
ann export-frames x-frames export-window-frames.png
ann export-image x-image export-window-image.png
ann export-real export-real export-overlays.png
cp "$RAW/r-empty.c.png" "$OUT/flight-empty.png"
