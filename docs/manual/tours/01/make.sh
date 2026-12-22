#!/bin/bash
# Makes the pictures of chapter 1 (docs/manual/img/01). Run from the repository root:
#   RVOX=/path/to/rvox.exe RAW=/path/to/scratch bash docs/manual/tours/01/make.sh
# Needs Python with Pillow. Set SKIP_TOURS=1 to rebuild the pictures from an earlier tour run.
set -e
. docs/manual/tours/lib.sh
OUT=docs/manual/img/01
mkdir -p "$OUT"
T=docs/manual/tours/01

if [ -z "$SKIP_TOURS" ]; then
  run_tour $T/01-window.tour 01a
  run_tour $T/02-load.tour 01b
fi

# ---- the window at a glance ---------------------------------------------------------------
ann $OUT/window-3d.jpg 01a window-3d -- \
  "rect:8/2/146/20;side=bottom" "rect:6/27/176/24;side=bottom" "rect:300/120/500/300;side=top;box=0" \
  "region.section.dataset;side=left" "region.section.flight-recorder;side=top" "status.message;dx=-2;dy=-2;dw=4;dh=4;side=top"
ann $OUT/window-slice.jpg 01a window-slice -- \
  "rect:8/2/146/20;side=bottom" "rect:6/27/176/24;side=bottom" "rect:300/200/200/200;side=top;box=0" \
  "region.section.dataset;side=left" "status.message;dx=-2;dy=-2;dw=4;dh=4;side=top"
ann $OUT/welcome.png 01a welcome crop 0.25 0.1 0.75 0.45 -- "text:Open folder...;side=left"
ann $OUT/tabs.png 01a tabs crop 0 0.3 1 1 -- "region.tab.3d;side=bottom" "region.tab.slice;side=bottom" "tabs.3d.info;side=bottom"
ann $OUT/status.png 01a status -- "status.message;side=top" "status.stats;side=top" "status.gpu;side=top"
ann $OUT/dataset.png 01a dataset-side crop 0 0.022 1 0.66 -- \
  "text:Name;side=left" "dataset.dimensions;side=left" "dataset.voxel-size;side=left" "text:Physical size;side=left" \
  "text:Memory;side=left" 'text:Source+dataset.decimation;side=left' 'text:"Pixel size"+text:Slices;side=left' 'text:"Load time"+text:Cache;side=left'
single $OUT/tooltip.png 01a tooltip
ann $OUT/error-dialog.png 01a error-full crop 0.27 0.38 0.73 0.72 -- "dialog.error.ok;side=bottom" "dialog.error.copy;side=bottom" "dialog.error.log-folder;side=bottom"

# ---- loading ------------------------------------------------------------------------------
ann $OUT/status-loading.png 01b loading-full crop 0 0.76 1 1 -- \
  'text:"Loading full resolution";side=top' "status.cancel;side=top" "status.message;side=top" "status.stats;side=top"
pair $OUT/preview-before-after.jpg 01b loading-full loaded-full "Preview (192 x 192 x 84 voxels)" "Full volume (504 x 504 x 220 voxels, 1/8)" 0 0.061 0.7006 0.894
ann $OUT/load-options.png 01b load-options -- \
  "load.decimation;side=right" "load.quality;side=right" "load.memory;side=left" "load.max-dim;side=right" "load.threads;side=right" \
  "load.preview+load.cache;side=right" "load.preview-size;side=right" "load.roi;side=right" "load.outcome;side=right" "load.reload;side=right"
single $OUT/decimation-list.png 01b decimation-list
pair $OUT/decimation-before-after.jpg 01b dec2 dec8 "Decimation 1/2 (2016 x 2016 x 878 voxels)" "Decimation 1/8 (504 x 504 x 220 voxels)" 0.1 0.15 0.9 0.9
ann $OUT/roi-fields.png 01b roi-set -- \
  "load.roi;side=right" "load.roi.z;side=right" "load.roi.x;side=right" "load.roi.y;side=right" "load.roi.reset;side=right" "load.outcome;side=right" "load.reload;side=right"
pair $OUT/roi-before-after.jpg 01b roi-before roi-after "Whole dataset (1/4)" "Region of interest (1/4)" 0.1 0.1 0.9 0.95
