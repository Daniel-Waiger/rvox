#!/usr/bin/env bash
# Records the video tutorials of RVox (see PLAN.md). The program records itself with its tours.
#
#   bash docs/manual/tours/08/make.sh              # all tutorials in the list below
#   bash docs/manual/tours/08/make.sh 02 11        # only these
#
# Needs: a release build of RVox and a desktop session of at least 1600 x 900 pixels.
# The tours open real windows. Do not put other windows on top of them.
# Environment variables:
#   RVOX_TUTORIAL_DATA  folder of the example data (PLAN.md, "The example data"); required
#   RVOX                path of rvox.exe          (default: target/release/rvox.exe)
#   OUT                 folder for the raw output (default: tour-out/manual/08)
#
# The pictures in docs/manual/img/08 are not made here. They came from the earlier tours of
# chapter 8 (in the history of this folder). 02b-stills.tour, make_pictures.py and
# make_frames.py belong to those.
set -euo pipefail
cd "$(dirname "$0")/../../../.."          # repository root
RVOX="${RVOX:-target/release/rvox.exe}"
OUT="${OUT:-tour-out/manual/08}"
: "${RVOX_TUTORIAL_DATA:?set RVOX_TUTORIAL_DATA to the folder of the example data}"
export RVOX_TUTORIAL_DATA
export RVOX_NO_UPDATE=1
TOURS=docs/manual/tours/08
VID=docs/manual/video

# The recording tours, in the order of the work (PLAN.md). A tutorial that needs a project or
# more variables gets them in record(), below.
ALL=(
  01-look-at-a-dataset
  02-measure-a-structure
  03-make-a-movie
  04-light
  11-pick-by-hand
)

record() {
  local name="$1" out="$OUT/${1%%-*}"
  rm -rf "$out"                           # a tour starts from clean settings
  mkdir -p "$out"
  "$RVOX" --tour "$TOURS/$name.tour" --tour-check
  "$RVOX" --tour "$TOURS/$name.tour" --tour-out "$out" 2>&1 | tee "$out/tour.log"
  cp "$out/$name.mp4" "$VID/"
}

mkdir -p "$VID"
for name in "${ALL[@]}"; do
  if [ $# -gt 0 ]; then
    case " $* " in *" ${name%%-*} "*) ;; *) continue ;; esac
  fi
  record "$name"
done
echo "done"
