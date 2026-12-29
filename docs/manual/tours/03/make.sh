#!/usr/bin/env bash
# Makes the pictures of chapter 3 (transfer function). Run from the repository root:
#   RVOX=path/to/rvox.exe RAW=some/scratch/folder bash docs/manual/tours/03/make.sh
# The pictures of the window, the panels and the menus come from docs/manual/tours/layout.sh.
set -e
RVOX=${RVOX:-rvox}
RAW=${RAW:-out/tour03}
OUT=docs/manual/img/03
T=docs/manual/tours/03
IT="python $T/imgtool.py"
mkdir -p "$RAW" "$OUT"
"$RVOX" --tour $T/tf.tour --tour-out "$RAW"
cp $T/specs/*.json "$RAW/"

# the 3-D pictures: the middle of the viewport
for f in "$RAW"/*-v.png "$RAW"/p-*.png "$RAW"/m-*.png "$RAW"/c-mip-*.png; do
  $IT crop "$f" "${f%.png}.c.png" 205 0 965 632
done
pair() { # before after out (a .jpg name gives a JPEG, at most 1400 pixels wide)
  "$RVOX" compose "$RAW/$1" "$RAW/$2" --labels Before After --arrow --out "$RAW/pair.png"
  case "$3" in
    *.jpg) $IT shrink "$RAW/pair.png" "$OUT/$3" 1400 jpg ;;
    *) $IT shrink "$RAW/pair.png" "$OUT/$3" 1400 ;;
  esac
}
pair b-before-v.c.png b-after-v.c.png tf-window-view.jpg
pair b-before-p.png b-after-p.png tf-window-handles.png
pair c-before-v.c.png c-after-v.c.png tf-opacity-view.jpg
pair c-before-p.png c-after-p.png tf-opacity-curve.png
pair c-mip-before.c.png c-mip-after.c.png tf-opacity-mip.jpg
pair d-before-v.c.png d-after-v.c.png tf-colour-view.jpg
pair e-before-v.c.png e-after-v.c.png tf-luminance-view.jpg
pair f-before-v.c.png f-after-v.c.png tf-smooth-view.jpg
pair f-before-p.png f-after-p.png tf-smooth-curve.png
pair g-before-v.c.png g-after-v.c.png tf-preset-view.jpg
pair h-before-v.c.png h-after-v.c.png tf-reset-view.jpg
cp "$RAW/b-log.png" "$OUT/tf-log.png"
cp "$RAW/g-list.png" "$OUT/tf-preset-list.png"
cp "$RAW/a-tooltip.png" "$OUT/tf-tooltip.png"

$IT sheet "$RAW/gallery4.png" 4 340 "$RAW/p-bone.c.png" "$RAW/p-soft-tissue.c.png" "$RAW/p-hot-metal.c.png" "$RAW/p-translucent-shell.c.png"
$IT shrink "$RAW/gallery4.png" "$OUT/tf-gallery4.jpg" 1400 jpg
$IT sheet "$RAW/gallery13.png" 4 340 "$RAW"/p-{greyscale,inverted,bone,soft-tissue,hot-metal,viridis-like,cool-warm,rainbow,x-ray-film,dense-only,one-peak,two-peaks,translucent-shell}.c.png
$IT shrink "$RAW/gallery13.png" "$OUT/tf-gallery-all.jpg" 1400 jpg
$IT sheet "$RAW/modes.png" 3 450 "$RAW"/m-{composite,mip,minip,average,iso}.c.png
$IT shrink "$RAW/modes.png" "$OUT/tf-modes.jpg" 1400 jpg

ann() { # spec base out
  "$RVOX" annotate "$RAW/$2.png" --spec "$RAW/$1.json" --out "$OUT/$3"
}
ann tf-canvas a-canvas tf-canvas.png
ann tf-rows a-rows tf-rows.png
