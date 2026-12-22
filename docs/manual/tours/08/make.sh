#!/usr/bin/env bash
# Makes every picture and video of docs/manual/08-tutorials.md.
#
#   bash docs/manual/tours/08/make.sh            # run from the repository root
#
# Needs: a release build of RVox (RVOX), the example dataset (opened by the tour scripts),
# and Python 3 with Pillow (PY). The poster pictures and the pictures of the finished movie also
# need OpenCV (PYCV) to read single frames from an MP4 file.
# Environment variables (all optional):
#   RVOX   path of rvox.exe          (default: target/release/rvox.exe)
#   PY     python with Pillow         (default: python)
#   PYCV   python with OpenCV         (default: same as PY)
#   OUT    folder for the raw output  (default: ${TMPDIR:-/tmp}/rvox-tutorials-08)
#   DATA   the example dataset        (default: E:/PROJECTS/WS-core/sandbox/dalit/14.9.26/110.26_5/REC)
set -euo pipefail
cd "$(dirname "$0")/../../../.."          # repository root
RVOX="${RVOX:-target/release/rvox.exe}"
PY="${PY:-python}"
PYCV="${PYCV:-$PY}"
OUT="${OUT:-${TMPDIR:-/tmp}/rvox-tutorials-08}"
DATA="${DATA:-E:/PROJECTS/WS-core/sandbox/dalit/14.9.26/110.26_5/REC}"
TOURS=docs/manual/tours/08
IMG=docs/manual/img/08
VID=docs/manual/video
mkdir -p "$OUT" "$IMG" "$VID"

# 1. Run the tours (they open real windows; do not touch the mouse or keyboard).
for t in 01-look-at-a-dataset 02-measure-a-structure 02b-stills 03-make-a-movie; do
  "$RVOX" --tour "$TOURS/$t.tour" --tour-check
  "$RVOX" --tour "$TOURS/$t.tour" --tour-out "$OUT" ${TOUR_EXTRA:-}
done
cp "$OUT"/0[123]-*.mp4 "$VID"/

# 2. The finished movie of tutorial 3, made on the command line (the Export window needs a file dialog).
"$RVOX" turntable "$DATA" --out "$OUT/result.mp4" --seconds 6 --fps 30 --size 1280x720 --preset "Hot metal" --view iso

# 3. Pictures: numbered pointers, before / after pairs, posters, frames of the finished movie.
"$PY" "$TOURS/make_pictures.py" --rvox "$RVOX" --out "$OUT" --img "$IMG" --specs "$TOURS/specs"
"$PYCV" "$TOURS/make_frames.py" --out "$OUT" --img "$IMG" --videos "$VID"
echo "done"
