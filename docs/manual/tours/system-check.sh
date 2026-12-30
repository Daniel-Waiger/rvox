#!/bin/bash
# Makes the pictures of the system check for chapters 1 and 7. Run from the repository root:
#   RVOX=/path/to/rvox.exe RAW=/path/to/scratch RVOX_LARGE_SCAN=/folder/of/make_large_scan \
#     bash docs/manual/tours/system-check.sh
# The scan: cargo run --release -p rvox-app --example make_large_scan -- <folder>
# Needs Python with Pillow. Set SKIP_TOURS=1 to rebuild the pictures from an earlier tour run.
set -e
. docs/manual/tours/lib.sh
IMG=docs/manual/img
if [ -z "$SKIP_TOURS" ]; then
  export RVOX_CACHE_DIR="$RAW/cache"
  RVOX_SYSTEM_CHECK=first run_tour docs/dev/tours/system-check.tour system
  RVOX_SYSTEM_CHECK=existing \
    RVOX_FAKE_SYSTEM="card=6 cards=1 memory=16 threads=8 power=battery laptop=yes side=2048 disk-free=18 speed=12" \
    run_tour docs/dev/tours/system-check-laptop.tour laptop
fi
single $IMG/07/system-check.png system m07-system-check
single $IMG/07/menu-tools.png system m07-menu-tools
single $IMG/07/system-check-laptop.png laptop m07-system-check-laptop
single $IMG/01/load-limits.png laptop m01-load-limits
