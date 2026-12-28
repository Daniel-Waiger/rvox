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
#   OUT                 folder for the raw output (default: tour-out/manual/08). It also keeps
#                       the project states after tutorials 5, 6, 9, 10 and 12 (OUT/projects).
#   RVOX_TUTORIAL_WORK  folder for the projects and exports of tutorials 5 to 13; required for
#                       them. The videos show this path: use a short name without a user name.
#                       Its particle_study.rvoxproj and export folder are written again.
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
  05-analysis-project
  06-train-a-classifier
  07-check-a-classifier
  08-prediction-in-3d
  09-count-with-a-classifier
  10-review-a-count
  11-pick-by-hand
  12-compare-groups
  13-updates-sharing-speed
)

# Puts the project of an earlier tutorial back, so that each take starts from the same state.
restore_project() {                       # $1 = the state after that tutorial: 05, 06, 09, 10 or 12
  local from="$OUT/projects/after$1.rvoxproj"
  [ -d "$from" ] || { echo "no project state $from: record tutorial $1 first" >&2; exit 1; }
  rm -rf "$RVOX_TUTORIAL_WORK/particle_study.rvoxproj"
  cp -r "$from" "$RVOX_TUTORIAL_WORK/particle_study.rvoxproj"
}

keep_project() {                          # $1 = the number of the tutorial just recorded
  mkdir -p "$OUT/projects"
  rm -rf "$OUT/projects/after$1.rvoxproj"
  cp -r "$RVOX_TUTORIAL_WORK/particle_study.rvoxproj" "$OUT/projects/after$1.rvoxproj"
}

# The variables and the project of one tutorial. It runs in a subshell of record().
prepare() {
  case "$1" in
    05-*|06-*|07-*|08-*|09-*|10-*|12-*|13-*)
      : "${RVOX_TUTORIAL_WORK:?set RVOX_TUTORIAL_WORK to a folder with a neutral name for the projects}"
      export RVOX_TOUR_WORK="$RVOX_TUTORIAL_WORK"
      mkdir -p "$RVOX_TUTORIAL_WORK" ;;
  esac
  case "$1" in
    05-*)
      rm -rf "$RVOX_TUTORIAL_WORK/particle_study.rvoxproj"
      export RVOX_ANALYSIS_ADD_SCAN="$RVOX_TUTORIAL_DATA/specimen_03;$RVOX_TUTORIAL_DATA/specimen_04;$RVOX_TUTORIAL_DATA/specimen_05" ;;
    06-*) restore_project 05 ;;
    07-*) restore_project 06 ;;
    08-*)
      restore_project 06
      rm -rf "$RVOX_TUTORIAL_WORK/export"
      mkdir -p "$RVOX_TUTORIAL_WORK/export"
      export RVOX_PREDICTION_EXPORT="$RVOX_TUTORIAL_WORK/export" ;;
    09-*) restore_project 06 ;;
    10-*)
      restore_project 09
      local add="" n
      for n in 06 07 08 09 10 11 12 13 14; do add="$add${add:+;}$RVOX_TUTORIAL_DATA/specimen_$n"; done
      export RVOX_ANALYSIS_ADD_SCAN="$add" ;;
    12-*) restore_project 10 ;;
    13-*)
      restore_project 12
      export USERNAME=user COMPUTERNAME=workstation ;;   # the lock dialog shows these names
  esac
  case "$1" in
    06-*|07-*|08-*|09-*|10-*|12-*|13-*) export RVOX_ANALYSIS_PROJECT="$RVOX_TUTORIAL_WORK/particle_study.rvoxproj" ;;
  esac
}

record() {
  local name="$1" out="$OUT/${1%%-*}"
  rm -rf "$out"                           # a tour starts from clean settings
  mkdir -p "$out"
  (
    prepare "$name"
    "$RVOX" --tour "$TOURS/$name.tour" --tour-check
    case "$name" in
      13-*)   # a first program holds the project open (the lock dialog of the video)
        "$RVOX" --tour docs/dev/tours/analysis-lock-hold.tour --tour-out "$out/hold" > "$out/hold.log" 2>&1 &
        sleep 5 ;;
    esac
    "$RVOX" --tour "$TOURS/$name.tour" --tour-out "$out" 2>&1 | tee "$out/tour.log"
    wait                                  # for the first program of tutorial 13
    case "$name" in 05-*|06-*|09-*|10-*|12-*) keep_project "${name%%-*}" ;; esac
  )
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
