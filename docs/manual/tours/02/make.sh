#!/bin/bash
# Makes the pictures of chapter 2 (docs/manual/img/02). Run from the repository root:
#   RVOX=/path/to/rvox.exe RAW=/path/to/scratch bash docs/manual/tours/02/make.sh
# Needs Python with Pillow. Set SKIP_TOURS=1 to rebuild the pictures from an earlier tour run.
set -e
. docs/manual/tours/lib.sh
OUT=docs/manual/img/02
mkdir -p "$OUT"
T=docs/manual/tours/02

if [ -z "$SKIP_TOURS" ]; then
  run_tour $T/01-render.tour 02a
  run_tour $T/02-mouse.tour 02b
  run_tour $T/03-clip.tour 02c
  run_tour $T/04-camera.tour 02d
fi

FIT="0.06 0.02 1 0.98"      # the box of the volume in an iso view
ALL="0 0 1 1"                # the whole viewport
DETAIL="0.3 0.35 0.7 0.8"    # the middle of a close-up
SPEC="0.08 0.15 0.88 0.8"    # the specimen at zoom 2.2

# ---- mouse -------------------------------------------------------------------------------
pair $OUT/mouse-orbit.jpg 02b start orbit-after "Before" "After left drag" $FIT
pair $OUT/mouse-pan.jpg 02b start pan-after "Before" "After right drag" $FIT
pair $OUT/mouse-zoom.jpg 02b start zoom-after "Before" "After 5 wheel notches" $FIT
pair $OUT/mouse-fit.jpg 02b zoom-after fit-after "Zoomed in" "After a double-click" $FIT

# ---- render ------------------------------------------------------------------------------
ann $OUT/render-section.png 02a render-section -- \
  "render.mode;side=right" "text:Sampling+render.sampling;side=right" "render.quality;side=left" "render.opacity;side=left" "text:Window+render.window;side=right" \
  "render.lighting;side=left" "render.light.enabled;side=right" \
  "render.light.ambient+render.light.diffuse+render.light.specular+render.light.shininess;side=right" \
  "render.light.azimuth+render.light.elevation;side=right" "render.background;side=left" "render.jitter;side=right" \
  "render.box+render.axes+render.scale-bar;side=right" "render.interactive-quality;side=right"
ann $OUT/render-iso-level.png 02a mode-iso-side crop 0 0 1 0.62 -- "render.iso;side=right"
gallery $OUT/render-modes.jpg 02a 3 \
  "Composite|Max intensity (MIP)|Average (X-ray)|Isosurface|Min intensity, whole volume|Min intensity, slab Z 44 % to 56 %" \
  "0.12 0.03 0.88 0.97" base mode-mip mode-average mode-iso mode-minip mode-minip-slab
pair $OUT/render-iso-level-pair.jpg 02a iso-low iso-high "iso level 0.25" "iso level 0.75" $FIT
gallery $OUT/render-opacity.jpg 02a 3 "opacity 0.3|opacity 1.00 (default)|opacity 3.0" "$FIT" opacity-low base opacity-high
gallery $OUT/render-window.jpg 02a 3 "window 0.004 to 0.271 (automatic)|window 0.08 to 0.271|window 0.004 to 0.12" "$FIT" base window-narrow window-low
pair $OUT/render-lighting.jpg 02a light-off base "Lighting off" "Lighting on" $FIT
gallery $OUT/render-background.jpg 02a 3 "Black (default)|Gradient dark blue to near black|White" "$ALL" base background-blue background-white
gallery $OUT/render-overlays.jpg 02a 2 "Box, axes, scale bar|Box off|Axes off|Scale bar off" "$ALL" base ov-nobox ov-noaxes ov-noscale
pair $OUT/render-sampling.jpg 02a sampling-linear sampling-nearest "Linear (default)" "Nearest" 0.1 0.2 0.9 0.9
pair $OUT/render-quality.jpg 02a quality-low quality-high "quality 0.25" "quality 4" $DETAIL
pair $OUT/render-jitter.jpg 02a jitter-off jitter-on "Jitter off (quality 0.25)" "Jitter on (quality 0.25)" $DETAIL
pair $OUT/render-moving.jpg 02a moving-draft moving-final "While the pointer moves (0.10)" "After it stops (1.00)" $DETAIL
gallery $OUT/render-light-a.jpg 02a 3 \
  "ambient 0|ambient 0.35 (default)|ambient 1|diffuse 0|diffuse 0.70 (default)|diffuse 1|specular 0|specular 0.25 (default)|specular 1" \
  "$SPEC" ls-ambient0 ls-default ls-ambient1 ls-diffuse0 ls-default ls-diffuse1 ls-specular0 ls-default ls-specular1
gallery $OUT/render-light-b.jpg 02a 3 \
  "shininess 6 (specular 1)|shininess 24 (specular 1)|shininess 128 (specular 1)|azimuth -80|azimuth 16.7 (default)|azimuth 80|elevation -70|elevation 21 (default)|elevation 70" \
  "$SPEC" ls-shin6 ls-shin24 ls-shin128 ls-az-left ls-default ls-az-right ls-el-down ls-default ls-el-up

# ---- clipping ----------------------------------------------------------------------------
ann $OUT/clip-section.png 02c clip-section-plane -- \
  "clip.box;side=right" "clip.x;side=right" "clip.y;side=right" "clip.z;side=right" "clip.reset;side=right" "clip.plane;side=right" \
  "text:Normal+clip.plane.axis;side=left" "clip.plane.from-view;side=right" "clip.plane.offset;side=right" "clip.plane.flip;side=right"
single $OUT/clip-section-box.png 02c clip-section-box
pair $OUT/clip-box.jpg 02c base box-after "Full volume" "X 0 to 0.55, Z 0 to 0.70" $FIT
pair $OUT/carve-steps.jpg 02c carve-hover carve-drag "Shift held, pointer on a face" "During the drag" $FIT
pair $OUT/carve.jpg 02c base carve-after "Before" "After the Shift + drag" $FIT
pair $OUT/carve-headon.jpg 02c headon-before headon-after "Top view, before" "After Shift + drag upwards" $FIT
gallery $OUT/clip-plane.jpg 02c 3 "No cutting plane|Plane from view|After Flip" "$FIT" base plane-after plane-flipped

# ---- camera ------------------------------------------------------------------------------
ann $OUT/camera-section.png 02d camera-section -- \
  "camera.view.front+camera.view.back+camera.view.left+camera.view.right+camera.view.top+camera.view.bottom;side=right" \
  "camera.view.iso;side=right" "camera.view.slice;side=right" "camera.view.fit;side=right" "text:Projection+camera.projection;side=right" "camera.fov;side=right"
gallery $OUT/camera-views.jpg 02d 4 "Front|Back|Left|Right|Top|Bottom|Iso|Slice" "0.15 0.08 0.85 0.92" \
  v-front v-back v-left v-right v-top v-bottom v-iso v-slice
pair $OUT/camera-projection.jpg 02d proj-persp proj-ortho "Perspective" "Orthographic" $ALL
pair $OUT/camera-fov.jpg 02d fov-15 fov-90 "field of view 15, then Fit" "field of view 90, then Fit" $FIT

# ---- crop region (built-in phantom) ------------------------------------------------------
bash $T/crop.sh
