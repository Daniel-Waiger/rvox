#!/usr/bin/env bash
# Chapter 5 pictures. Run from the repository root:  docs/manual/tours/05/make.sh
# Needs: rvox.exe (RVOX), Python with Pillow, the example dataset named in the tour.
set -euo pipefail
RVOX="${RVOX:-c:/Skyscan/software transfer/rvox-wt/bin/rvox.exe}"
RAW="${RAW:-C:/Users/Danielw/AppData/Local/Temp/4/claude/s/942508183114/scratchpad/manual-slice/05}"
OUT=docs/manual/img/05
T=docs/manual/tours
mkdir -p "$RAW" "$OUT"

if [ -z "${SKIP_TOUR:-}" ]; then
  "$RVOX" --tour $T/05/slice-view.tour --tour-check
  "$RVOX" --tour $T/05/slice-view.tour --tour-out "$RAW"
fi

python $T/mkspec_slice.py $T/05/defs.json "$RAW"
for p in layout section readout ortho; do
  "$RVOX" annotate "$RAW/$p.png" --spec "$RAW/$p.spec.json" --out "$RAW/$p-a.png" > /dev/null
  python $T/finish.py "$RAW/$p-a.png" "$OUT/$p.png"
done

pair() {  # pair <before> <after> <name> <label1> <label2>
  "$RVOX" compose "$RAW/$1.png" "$RAW/$2.png" --labels "$4" "$5" --arrow --out "$RAW/$3-c.png" > /dev/null
  python $T/finish.py "$RAW/$3-c.png" "$OUT/$3.png"
}
pair plane-xz plane-yz planes "XZ plane (z down)" "YZ plane (z down)"
pair step-before step-after step "Slice 300" "Slice 330"
pair zoom-before zoom-after zoom "Fitted" "Zoomed in"
pair zoom-after pan-after pan "Zoomed in" "After a middle-button drag"
pair pan-after fit-after fit "Panned" "After Fit image to view"
pair window-before window-after window "Window 0 to 255" "After Auto"
pair colours-before colours-after colours "Grey" "Transfer-function colours"
pair cross-on cross-off crosshair "Crosshair on" "Crosshair off"
pair move-before move-after crosshair-move "Before" "After a drag in the XY pane"
python $T/finish.py "$RAW/ortho-readout-large.png" "$OUT/ortho-readout.png"
