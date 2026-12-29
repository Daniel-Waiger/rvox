#!/bin/bash
# Makes the pictures of chapter 1 (docs/manual/img/01). Run from the repository root:
#   RVOX=/path/to/rvox.exe RAW=/path/to/scratch bash docs/manual/tours/01/make.sh
# Needs Python with Pillow. Set SKIP_TOURS=1 to rebuild the pictures from an earlier tour run.
# The pictures of the window, the panels and the menus come from docs/manual/tours/layout.sh.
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
ann $OUT/welcome.png 01a welcome crop 0.25 0.1 0.75 0.45 -- "text:Open folder...;side=left"
ann $OUT/status.png 01a status -- "status.message;side=top" "status.stats;side=top" "status.gpu;side=top"
single $OUT/tooltip.png 01a tooltip
ann $OUT/error-dialog.png 01a error-full crop 0.27 0.38 0.73 0.72 -- "dialog.error.ok;side=bottom" "dialog.error.copy;side=bottom" "dialog.error.log-folder;side=bottom"

# ---- loading ------------------------------------------------------------------------------
ann $OUT/status-loading.png 01b loading-full crop 0 0.76 1 1 -- \
  'text:"Loading full resolution";side=top' "status.cancel;side=top" "status.message;side=top" "status.stats;side=top"
pair $OUT/preview-before-after.jpg 01b loading-full loaded-full "Preview (192 x 192 x 84 voxels)" "Full volume (504 x 504 x 220 voxels, 1/8)" 0 0.061 0.7006 0.894
single $OUT/decimation-list.png 01b decimation-list
pair $OUT/decimation-before-after.jpg 01b dec2 dec8 "Decimation 1/2 (2016 x 2016 x 878 voxels)" "Decimation 1/8 (504 x 504 x 220 voxels)" 0.1 0.15 0.9 0.9
pair $OUT/roi-before-after.jpg 01b roi-before roi-after "Whole dataset (1/4)" "Region of interest (1/4)" 0.1 0.1 0.9 0.95
