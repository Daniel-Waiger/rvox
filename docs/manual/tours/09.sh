#!/bin/bash
# Collects the pictures of chapter 9 from the "m09-" shots of the tours in docs/dev/tours. Each of
# those tours says at its top how to run it and which demo project it needs. Run from the
# repository root, after the tours:
#   RVOX=/path/to/rvox.exe SHOTS=/path/to/out bash docs/manual/tours/09.sh
# SHOTS holds one folder for each tour, with the name of the tour. A picture without its shot is
# left as it is, and its name is printed.
. docs/manual/tours/lib.sh
OUT=docs/manual/img/09

# take TOUR SHOT PICTURE : copy a shot, at most 1400 pixels wide
take() {
  local src="$SHOTS/$1/m09-$2.png"
  if [ -f "$src" ]; then $PICS fit "$src" "$OUT/$3.png" 1400; else echo "no shot for $3.png"; fi
}

take analysis-train start start
take analysis-train train train
take analysis-train uncertainty train-uncertainty
take analysis-train features train-features
take analysis-large features-large train-large
take analysis-wipe train-wipe train-wipe
take analysis-checks train-check train-check
take analysis-checks train-grey train-grey
take analysis-project menu project-menu
take analysis-project datasets datasets
take analysis-project project-line project-line
take analysis-project blind datasets-hidden
take analysis-project group-sizes group-sizes
take analysis-project new-project new-project
take analysis-project groups groups-window
take analysis-project groups-delete groups-delete
take analysis-mask mask mask
take analysis-mask mask-methods mask-methods
take analysis-mask mask-advanced mask-advanced
take analysis-mask mask-in-use mask-in-use
take analysis-mask mask-3d mask-3d
take analysis-mask-train mask-train mask-train
take analysis-mask-count mask-count mask-count
take analysis-runall run-all run-all
take analysis-runall run-all-done run-all-done
take analysis-lock lock lock
take analysis-predict3d predict-3d predict-3d
take analysis-predict3d predict-only predict-only
take analysis-predict3d predict-export predict-export
take analysis-predict-fill predict-filling predict-filling
take analysis-count count count
take analysis-count count-panel count-panel
take analysis-count review review
take analysis-count-controls count-unsaved count-unsaved
take analysis-count-controls count-shape count-shape
take analysis-count-controls count-export-volume count-export-volume
take analysis-count-project count-surface count-surface
take analysis-count-project count-find-clip count-find-clip
take analysis-compare compare compare
take analysis-compare compare-table compare-table
take analysis-compare-counts compare-mixed compare-mixed

D="$SHOTS/analysis-count-project"
if [ -f "$D/m09-count-draft.png" ]; then
  "$RVOX" compose "$D/m09-count-draft.png" "$D/m09-count-draft-table.png" --out "$D/draft.png" > /dev/null
  $PICS fit "$D/draft.png" $OUT/count-draft.png 1400
fi
D="$SHOTS/analysis-smooth"
if [ -f "$D/m09-smooth-before.png" ]; then
  "$RVOX" compose "$D/m09-smooth-before.png" "$D/m09-smooth-after.png" --labels "Off" "Smooth the result" --out "$D/smooth.png" > /dev/null
  $PICS fit "$D/smooth.png" $OUT/smooth.png 1400
fi
D="$SHOTS/analysis-second-pass"
if [ -f "$D/m09-second-before.png" ]; then
  "$RVOX" compose "$D/m09-second-before.png" "$D/m09-second-after.png" --labels "Off" "Second pass" --out "$D/second.png" > /dev/null
  $PICS fit "$D/second.png" $OUT/second-pass.png 1400
fi
take analysis-second-pass second-panel second-panel
D="$SHOTS/analysis-check-changed"
if [ -f "$D/m09-changed-tint.png" ]; then
  "$RVOX" compose "$D/m09-changed-tint.png" "$D/m09-changed-cured.png" --labels "Second pass, not checked" "Gaps painted" --out "$D/changed.png" > /dev/null
  $PICS fit "$D/changed.png" $OUT/check-changed.png 1400
fi
take analysis-check-changed changed-panel check-changed-panel
# Slices with noise: as PNG they would be 0.8 MB each.
D="$SHOTS/analysis-propose"
if [ -f "$D/m09-propose-groups.png" ]; then
  for p in groups merged 3d labels; do $PICS jpg "$D/m09-propose-$p.png" "$OUT/propose-$p.jpg" 1400; done
fi
RAW=$SHOTS
ann $OUT/analysis-tab.png analysis-project m09-analysis-tab -- \
  "region.section.project;side=left" "region.section.train;side=left" "region.section.count;side=left" "region.section.all-scans;side=left" \
  "analysis.picture;side=bottom" "slice.plane.xy+slice.index;side=bottom"
