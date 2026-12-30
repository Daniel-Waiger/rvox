#!/bin/bash
# Makes the pictures of the window, the side panel and the menus for chapters 1 to 5 and 7, on the
# built-in phantom. Run from the repository root:
#   RVOX=/path/to/rvox.exe RAW=/path/to/scratch RVOX_NEUTRAL_SCAN=P:/tutorial/scan_01 \
#     bash docs/manual/tours/layout.sh
# RVOX_NEUTRAL_SCAN is any small scan folder whose path may show in a picture (the list "Open
# recent"). The make.sh scripts of the chapters make the pictures of the example dataset.
# RVOX_SYSTEM_CHECK=quiet is set below: Load options shows the limits of the computer that makes the
# pictures. The pictures of the system check come from docs/manual/tours/system-check.sh.
# Needs Python with Pillow. Set SKIP_TOURS=1 to rebuild the pictures from an earlier tour run.
set -e
. docs/manual/tours/lib.sh
IMG=docs/manual/img
if [ -z "$SKIP_TOURS" ]; then
  RVOX_SYSTEM_CHECK=quiet run_tour docs/manual/tours/layout-panels.tour layout
fi
I="python docs/manual/tours/03/imgtool.py"

# ---- chapter 1
ann $IMG/01/window-3d.jpg layout window-3d -- \
  "rect:8/2/262/20;side=right" "rect:6/27/238/24;side=bottom" "rect:300/160/600/500;side=top;box=0" \
  "rect:1248/34/344/696;side=left" "rect:1248/740/344/126;side=left" "status.message;dx=-2;dy=-2;dw=4;dh=4;side=top"
ann $IMG/01/window-slice.jpg layout window-slice -- \
  "rect:8/2/262/20;side=right" "rect:6/27/238/24;side=bottom" "rect:200/250/330/330;side=top;box=0" \
  "region.section.dataset;side=left" "status.message;dx=-2;dy=-2;dw=4;dh=4;side=top"
ann $IMG/01/tabs.png layout tabs crop 0 0.3 1 1 -- "region.tab.3d;side=bottom" "region.tab.slice;side=bottom" "region.tab.analysis;side=bottom" "tabs.3d.info;side=bottom"
ann $IMG/01/dataset.png layout dataset -- \
  "text:Name;side=left" "dataset.dimensions;side=right" "dataset.voxel-size;side=right" 'text:"Physical size";side=left' "load.line;side=right" "advanced.dataset;side=left"
ann $IMG/01/load-options.png layout load-options -- \
  "load.decimation;side=right" "text:Fast+load.quality;side=right" "load.memory;side=right" "load.max-dim;side=right" "load.threads;side=right" \
  "load.preview+load.cache;side=right" "load.preview-size;side=right" "load.roi;side=right" "load.outcome;side=right" "load.reload;side=right"
ann $IMG/01/roi-fields.png layout roi-fields -- \
  "load.roi;side=right" "text:\"Z (slices)\"+load.roi.z;side=right" "text:\"X (columns)\"+load.roi.x;side=right" "text:\"Y (rows)\"+load.roi.y;side=right" "load.roi.reset;side=right" "load.outcome;side=right" "load.reload;side=right"

single $IMG/01/decimation-list.png layout decimation-list

# ---- chapter 2
ann $IMG/02/render-section.png layout render-section -- \
  "render.mode;side=right" "render.quality;side=right" "render.opacity;side=right" "render.light.enabled;side=right" "advanced.render;side=left" \
  "text:Sampling+render.sampling;side=right" "text:Window+render.window;side=right" "render.lighting;side=left" "render.background;side=right" \
  "render.jitter+render.scale-bar;side=left" "render.interactive-quality;side=right"
ann $IMG/02/render-iso-level.png layout render-iso -- "render.iso;side=right"
ann $IMG/02/clip-section.png layout clip-plane -- \
  "clip.box;side=right" "text:\"X (columns)\"+clip.x;side=right" "text:\"Y (rows)\"+clip.y;side=right" "text:\"Z (slices)\"+clip.z;side=right" "clip.reset;side=right" "clip.plane;side=right" \
  "text:Normal+clip.plane.axis;side=left" "clip.plane.from-view;side=right" "clip.plane.offset;side=right" "clip.plane.flip;side=right"
single $IMG/02/clip-section-box.png layout clip-box
ann $IMG/02/camera-section.png layout camera-section -- \
  "camera.view.front+camera.view.back+camera.view.left+camera.view.right+camera.view.top+camera.view.bottom;side=right" \
  "camera.view.iso;side=left" "camera.view.slice;side=bottom" "camera.view.fit;side=right" "text:Projection+camera.projection;side=right" "camera.fov;side=right"

# ---- chapter 3
ann $IMG/03/tf-histogram.png layout tf-section -- "tf.log;side=left" 'text:"Window:"+tf.window;side=right' "tf.histogram;side=left" "text:Preset+tf.presets;side=right" "advanced.colours;side=left"
ann $IMG/03/tf-buttons.png layout tf-buttons -- "tf.load;side=bottom" "tf.save;side=bottom" "tf.import;side=bottom" "tf.reset;side=bottom"

ann $IMG/03/tf-canvas.png layout tf-canvas -- "tf.canvas;side=left" "tf.preview;side=left" 'text:"Point 2:"+tf.point;side=left'
ann $IMG/03/tf-rows.png layout tf-rows -- "tf.channel.opacity;side=left" "tf.interp.linear;side=right" "tf.interp.smooth;side=left" "tf.log-histogram;side=right"
cp "$RAW/layout/tf-preset-list.png" $IMG/03/tf-preset-list.png
for n in opacity smooth; do
  "$RVOX" compose "$RAW/layout/tf-$n-1.png" "$RAW/layout/tf-$n-2.png" --labels Before After --arrow --out "$RAW/layout/pair.png" > /dev/null
  $I shrink "$RAW/layout/pair.png" $IMG/03/tf-$n-curve.png 1400
done

# ---- chapter 4
single $IMG/04/flight-empty.png layout movie-empty
ann $IMG/04/flight-panel.png layout movie-panel -- \
  "flight.play;side=top" "flight.rewind;side=top" "flight.add-key+flight.turntable;side=right" "flight.scrub;side=right" "flight.export-movie;side=right" \
  "advanced.movie;side=left" "flight.update+flight.remove;side=right" "text:fps+flight.fps;side=left" "flight.loop;side=right" "flight.export-frames+flight.clear;side=right"

# ---- chapter 5
ann $IMG/05/layout.png layout slices-layout -- \
  "rect:4/60/92/16;side=right" "region.slice.xy;inset=60;side=left;box=0" "rect:8/846/84/22;side=right" "region.section.slice-view;side=left" "region.section.measure;side=left"
ann $IMG/05/section.png layout slice-section -- \
  "slice.plane.xy+slice.ortho;side=right" "slice.index;side=top" "slice.last;side=right" "text:Window+slice.window;side=left" "slice.window-auto;side=right" \
  "slice.fit;side=right" "advanced.slices;side=left" "slice.colours+slice.crosshair;side=right"
ann $IMG/05/ortho.png layout ortho -- \
  "region.slice.xy;side=left" "region.slice.xz;side=left" "region.slice.yz;side=right" "region.slice.readout;side=right" \
  'text:"XY slice (z)"+text:"YZ slice (x)"+slice.ortho.index;side=bottom' "slice.crosshair;side=left" "slice.ortho;side=top"
single $IMG/06/panel-empty.png layout measure-empty

# ---- chapter 7
ann $IMG/07/menu-bar.png layout m-bar -- "menu.file;side=bottom" "menu.project;side=bottom" "menu.view;side=bottom" "menu.tools;side=bottom" "menu.help;side=bottom"
for n in file recent export-volume view views projection palette; do cp "$RAW/layout/m-$n.png" "$IMG/07/menu-$n.png"; done
cp "$RAW/layout/w-help.png" $IMG/07/mouse-controls.png
"$RVOX" compose "$RAW/layout/s-with.png" "$RAW/layout/s-without.png" --labels "Side panel shown" "Side panel hidden" --arrow --out "$RAW/layout/panels.png" > /dev/null
$I shrink "$RAW/layout/panels.png" $IMG/07/panels.jpg 1400 jpg
$PICS gallery $IMG/07/palettes.jpg 4 "Standard|Colour-blind safe|High contrast|Grey only" "$RAW"/layout/pal-{1,2,3,4}.png
