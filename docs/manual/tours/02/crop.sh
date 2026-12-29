#!/bin/bash
# Makes the pictures of the section "Crop region" of chapter 2. It needs no dataset. Run from the
# repository root (make.sh runs it too):
#   RVOX=/path/to/rvox.exe RAW=/path/to/scratch bash docs/manual/tours/02/crop.sh
set -e
. docs/manual/tours/lib.sh
OUT=docs/manual/img/02
if [ -z "$SKIP_TOURS" ]; then
  rm -rf "$RAW/02e-substacks"
  mkdir -p "$RAW/02e-substacks"
  export RVOX_CROP_EXPORT="$RAW/02e-substacks"
  run_tour docs/manual/tours/02/05-crop.tour 02e
fi
VIEW="0.12 0.02 0.88 0.98"
ann $OUT/crop-section.png 02e crop-section -- \
  "text:Add+crop.add.freeform;side=left" "crop.undo;side=right" "crop.list;side=left" "crop.name;side=right" "crop.remove;side=right" \
  "crop.show;side=left" "crop.look.all+crop.look.inside;side=right" "crop.save+crop.save-all;side=right" \
  "text:\"Lengths in\"+crop.unit;side=right;dw=159" "text:\"Centre X, Y, Z\"+crop.centre.z;side=left" "text:\"Diameters, length\"+crop.size.z;side=left" "text:\"Turn X, Y, Z\"+crop.angles.z;side=left" \
  "crop.circular;side=right" "crop.fit-volume+crop.reset-turn;side=right"
ann $OUT/crop-handles.jpg 02e crop-all crop $VIEW -- "crop.handle.move;side=top" "crop.handle.y-min;side=left" "crop.handle.turn-z;side=right"
gallery $OUT/crop-look.jpg 02e 3 "All|Dim outside|Only inside" "$VIEW" crop-all crop-dim crop-inside
pair $OUT/crop-turn.jpg 02e crop-all crop-turn "Before" "During the drag of a ring" $VIEW
pair $OUT/crop-freeform.jpg 02e crop-outline crop-freeform "The outline, while you draw it" "Only inside, seen from another side" $VIEW
single $OUT/crop-rod.jpg 02e crop-rod $VIEW
ann $OUT/crop-window.png 02e crop-window -- "crop.window.resolution.loaded+crop.window.resolution.full;side=right" "crop.window.voxels.turned+crop.window.voxels.original;side=right" "crop.window.start;side=left"
single $OUT/crop-done.png 02e crop-done
