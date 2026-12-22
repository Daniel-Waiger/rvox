#!/usr/bin/env bash
# Chapter 6 pictures. Run from the repository root:  docs/manual/tours/06/make.sh
set -euo pipefail
RVOX="${RVOX:-target/release/rvox.exe}"
RAW="${RAW:-tour-out/manual/06}"
OUT=docs/manual/img/06
T=docs/manual/tours
mkdir -p "$RAW" "$OUT"

if [ -z "${SKIP_TOUR:-}" ]; then
  "$RVOX" --tour $T/06/measure.tour --tour-check
  "$RVOX" --tour $T/06/measure.tour --tour-out "$RAW"
fi

python $T/mkspec_slice.py $T/06/defs.json "$RAW"
for p in wand-options list list-columns picklist bylabel; do
  "$RVOX" annotate "$RAW/$p.png" --spec "$RAW/$p.spec.json" --out "$RAW/$p-a.png" > /dev/null
  python $T/finish.py "$RAW/$p-a.png" "$OUT/$p.png"
done

pair() {  # pair <before> <after> <name> <label1> <label2>
  "$RVOX" compose "$RAW/$1.png" "$RAW/$2.png" --labels "$4" "$5" --arrow --out "$RAW/$3-c.png" > /dev/null
  python $T/finish.py "$RAW/$3-c.png" "$OUT/$3.png"
}
pair line-before line-after line "Before" "After the drag"
pair freehand-before freehand-after freehand "Before" "After the drag"
pair polygon-before polygon-after polygon "Before" "After the double-click"
pair wand-before wand-after wand "Before" "After one click"
pair tol-low tol-high tolerance "Tolerance 10" "Tolerance 20"
pair diag-off diag-on diagonal "Diagonal neighbours off" "Diagonal neighbours on"
pair noise-wand noise-smooth smoothing "Smoothing 0" "Smoothing 3"
pair noise-smooth noise-polygon noise "Magic wand, Smoothing 3" "Polygon"
pair noise-smooth1 noise-smooth4 smoothing-radius "Smoothing 1" "Smoothing 4"
pair jump-before jump-after jump "Slice 270 on screen" "After a click on a row of slice 300"
pair coords-menu coords-source coords "Coordinates: µm" "Coordinates: source voxels"
pair list stats-xyz-off stats-xyz "Stats and xyz on" "Stats and xyz off"
pair picklist picklist-after pick "Typing in a label field" "After Down and Enter"
for e in emph-before emph-after; do python $T/pics.py crop "$RAW/$e.png" "$RAW/$e-c.png" 0.10 0.28 0.78 0.72; done
pair emph-before-c emph-after-c emphasis "Before" "After a click on the name shape A"
pair merge1-before merge1-after merge-into "Before" "After Merge into oval B"
pair merge2-before merge2-after merge-ticked "Two labels ticked" "After Merge"
pair rename-confirm rename-after rename-join "Rename onto an existing label" "After Merge"
for p in tolerance-typed smoothing-typed smoothing-off panel-empty clear-confirm volume-tip2 ortho-measure ortho-measure-list line-status freehand-status polygon-status wand-status noise-wand-status noise-smooth-status; do
  python $T/finish.py "$RAW/$p.png" "$OUT/$p.png"
done
