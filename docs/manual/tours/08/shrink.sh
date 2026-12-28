#!/usr/bin/env bash
# Makes the small copies of the tutorial videos that the repository keeps.
#
#   FFMPEG=<path of ffmpeg> bash docs/manual/tours/08/shrink.sh <folder of the recordings> [NN ...]
#
# make.sh writes recordings of about 25 to 60 MB each. This script writes each one again with
# the H.264 encoder of ffmpeg (quality 23, slow preset): about 5 to 15 MB, with no visible change
# in the text. Keep the recordings outside the repository; use them for a video channel.
set -euo pipefail
cd "$(dirname "$0")/../../../.."          # repository root
FFMPEG="${FFMPEG:-ffmpeg}"
SRC="${1:?give the folder of the recordings}"
shift
VID=docs/manual/video
mkdir -p "$VID"
for f in "$SRC"/*.mp4; do
  name="$(basename "$f")"
  if [ "$#" -gt 0 ]; then
    case " $* " in *" ${name%%-*} "*) ;; *) continue ;; esac
  fi
  "$FFMPEG" -y -loglevel error -i "$f" -c:v libx264 -preset slow -crf 23 -pix_fmt yuv420p \
    -threads 8 -movflags +faststart -an "$VID/$name"
  echo "$name: $(( $(stat -c %s "$VID/$name") / 1000000 )) MB"
done
