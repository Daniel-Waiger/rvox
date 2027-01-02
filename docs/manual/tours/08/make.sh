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
#                       the project states after tutorials 7, 9, 14, 15 and 17 (OUT/projects) and
#                       the finished recordings (OUT/masters). These are 25 to 60 MB each: never put
#                       them into the repository. shrink.sh makes the small copies for it.
#   RVOX_TUTORIAL_WORK  folder for the projects and exports; required for tutorials 1, 2,
#                       4, 5, 7 to 15, 17 and 18. The videos show this path: use a short name without
#                       a user name, for example P:/tutorial. Its particle_study.rvoxproj and
#                       the folders export, substacks and report are written again.
#
# The pictures in docs/manual/img/08 are not made here: make_pictures.py takes them from the
# finished videos in docs/manual/video.
set -euo pipefail
cd "$(dirname "$0")/../../../.."          # repository root
RVOX="${RVOX:-target/release/rvox.exe}"
OUT="${OUT:-tour-out/manual/08}"
: "${RVOX_TUTORIAL_DATA:?set RVOX_TUTORIAL_DATA to the folder of the example data}"
export RVOX_TUTORIAL_DATA
export RVOX_NO_UPDATE=1
TOURS=docs/manual/tours/08
MASTERS="$OUT/masters"

# The recording tours, in the order of the work (PLAN.md). A tutorial that needs a project or
# more variables gets them in prepare(), below.
ALL=(
  01-look-at-a-dataset
  02-find-your-way
  03-measure-a-structure
  04-cut-a-part
  05-make-a-movie
  06-light
  07-analysis-project
  08-mask-and-count
  09-train-a-classifier
  10-propose-classes
  11-check-a-classifier
  12-use-the-neighbours
  13-prediction-in-3d
  14-count-with-a-classifier
  15-review-a-count
  16-pick-by-hand
  17-compare-groups
  18-updates-sharing-speed
)

# Puts the project of an earlier tutorial back, so that each take starts from the same state.
restore_project() {                       # $1 = the state after that tutorial: 07, 09, 14, 15 or 17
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

# An empty folder of the work folder, for an export.
empty_folder() {                          # $1 = its name
  rm -rf "${RVOX_TUTORIAL_WORK:?}/$1"
  mkdir -p "$RVOX_TUTORIAL_WORK/$1"
}

# The variables and the project of one tutorial. It runs in a subshell of record().
# Tutorials 3, 6 and 16 need nothing but the example data. The files of tutorial 5 and the cache
# of tutorial 1 go into the work folder.
prepare() {
  case "$1" in
    01-*|02-*|04-*|05-*|07-*|08-*|09-*|10-*|11-*|12-*|13-*|14-*|15-*|17-*|18-*)
      : "${RVOX_TUTORIAL_WORK:?set RVOX_TUTORIAL_WORK to a folder with a neutral name}"
      export RVOX_TOUR_WORK="$RVOX_TUTORIAL_WORK"
      mkdir -p "$RVOX_TUTORIAL_WORK" ;;
  esac
  case "$1" in
    01-*)   # a first start: the system check, with a cache of its own
      empty_folder cache
      export RVOX_SYSTEM_CHECK=first RVOX_CACHE_DIR="$RVOX_TUTORIAL_WORK/cache"
      export RVOX_OPEN_FOLDER="$RVOX_TUTORIAL_DATA/specimen_01" ;;
    05-*)
      empty_folder movie
      export RVOX_MOVIE_EXPORT="$RVOX_TUTORIAL_WORK/movie/my_movie.mp4" ;;
    02-*)
      empty_folder report
      export RVOX_REPORT_DIR="$RVOX_TUTORIAL_WORK/report" ;;
    04-*)
      empty_folder substacks
      export RVOX_CROP_EXPORT="$RVOX_TUTORIAL_WORK/substacks" ;;
    07-*)
      rm -rf "$RVOX_TUTORIAL_WORK/particle_study.rvoxproj"
      export RVOX_ANALYSIS_ADD_SCAN="$RVOX_TUTORIAL_DATA/specimen_03;$RVOX_TUTORIAL_DATA/specimen_04;$RVOX_TUTORIAL_DATA/specimen_05" ;;
    08-*|09-*|10-*) restore_project 07 ;;     # 8 and 10 work on a copy that is not kept
    11-*|14-*) restore_project 09 ;;          # 11 works on a copy that is not kept
    12-*) restore_project 07 ;;               # its own classifier, see below; not kept
    13-*)
      restore_project 09
      empty_folder export
      export RVOX_PREDICTION_EXPORT="$RVOX_TUTORIAL_WORK/export" ;;
    15-*)
      restore_project 14
      local add="" n
      for n in 06 07 08 09 10 11 12 13 14; do add="$add${add:+;}$RVOX_TUTORIAL_DATA/specimen_$n"; done
      export RVOX_ANALYSIS_ADD_SCAN="$add" ;;
    17-*) restore_project 15 ;;
    18-*)
      restore_project 17
      export USERNAME=user COMPUTERNAME=workstation ;;   # the lock dialog shows these names
  esac
  case "$1" in
    08-*|09-*|10-*|11-*|12-*|13-*|14-*|15-*|17-*|18-*)
      export RVOX_ANALYSIS_PROJECT="$RVOX_TUTORIAL_WORK/particle_study.rvoxproj" ;;
  esac
  case "$1" in
    12-*)   # a classifier with few strokes, on which the second pass fails
      "$RVOX" --tour "$TOURS/prepare/12-few-strokes.tour" --tour-out "$OUT/12-prepare" > "$OUT/12-prepare.log" 2>&1 ;;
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
      18-*)   # a first program holds the project open (the lock dialog of the video)
        "$RVOX" --tour docs/dev/tours/analysis-lock-hold.tour --tour-out "$out/hold" > "$out/hold.log" 2>&1 &
        sleep 5 ;;
    esac
    "$RVOX" --tour "$TOURS/$name.tour" --tour-out "$out" 2>&1 | tee "$out/tour.log"
    wait                                  # for the first program of tutorial 18
    case "$name" in 07-*|09-*|14-*|15-*|17-*) keep_project "${name%%-*}" ;; esac
  )
  cp "$out/$name.mp4" "$MASTERS/"
}

mkdir -p "$MASTERS"
for name in "${ALL[@]}"; do
  if [ $# -gt 0 ]; then
    case " $* " in *" ${name%%-*} "*) ;; *) continue ;; esac
  fi
  record "$name"
done
echo "done"
