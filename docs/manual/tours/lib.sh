# Helpers shared by the make.sh scripts of the manual. Source it: . docs/manual/tours/lib.sh
# Needs: RVOX (path of rvox.exe), RAW (folder with the raw tour output), PICS (python pics.py), MKSPEC.

TOURS=docs/manual/tours
PICS="python $TOURS/pics.py"
MKSPEC="python $TOURS/mkspec.py"
RVOX=${RVOX:-rvox}
RAW=${RAW:-tour-out/manual}

# run_tour SCRIPT OUTSUBDIR : run a tour script, raw pictures go to $RAW/OUTSUBDIR
run_tour() {
  mkdir -p "$RAW/$2"
  "$RVOX" --tour "$1" --tour-out "$RAW/$2" || { echo "tour $1 failed" >&2; exit 1; }
}

# ann OUTFILE RAWDIR SHOT [CROP x0 y0 x1 y1] -- ITEM... : numbered pointers (see mkspec.py), optional crop afterwards.
ann() {
  local out=$1 dir=$2 shot=$3; shift 3
  local crop=""
  if [ "$1" = crop ]; then crop="$2 $3 $4 $5"; shift 5; fi
  [ "$1" = "--" ] && shift
  $MKSPEC "$RAW/$dir/$shot.json" "$RAW/$dir/$shot.spec.json" "$@" || exit 1
  "$RVOX" annotate "$RAW/$dir/$shot.png" --spec "$RAW/$dir/$shot.spec.json" --out "$RAW/$dir/$shot.ann.png" > /dev/null || exit 1
  if [ -n "$crop" ]; then
    $PICS crop "$RAW/$dir/$shot.ann.png" "$RAW/$dir/$shot.ann2.png" $crop
    local src="$RAW/$dir/$shot.ann2.png"
  else
    local src="$RAW/$dir/$shot.ann.png"
  fi
  case "$out" in
    *.jpg) $PICS jpg "$src" "$out" 1400 ;;
    *) $PICS fit "$src" "$out" 1400 ;;
  esac
}

# pair OUT.jpg RAWDIR BEFORE AFTER "Label1" "Label2" [x0 y0 x1 y1] : crop both, compose, save as JPEG
pair() {
  local out=$1 dir=$2 a=$3 b=$4 l1=$5 l2=$6; shift 6
  local c=${*:-0 0 1 1}
  $PICS crop "$RAW/$dir/$a.png" "$RAW/$dir/$a.c.png" $c
  $PICS crop "$RAW/$dir/$b.png" "$RAW/$dir/$b.c.png" $c
  "$RVOX" compose "$RAW/$dir/$a.c.png" "$RAW/$dir/$b.c.png" --labels "$l1" "$l2" --arrow --out "$RAW/$dir/$a-$b.pair.png" > /dev/null || exit 1
  $PICS jpg "$RAW/$dir/$a-$b.pair.png" "$out" 1400
}

# gallery OUT.jpg RAWDIR COLS "cap1|cap2|..." "x0 y0 x1 y1" SHOT... : crop each shot, grid with captions
gallery() {
  local out=$1 dir=$2 cols=$3 caps=$4 c=$5; shift 5
  local files=()
  for s in "$@"; do
    $PICS crop "$RAW/$dir/$s.png" "$RAW/$dir/$s.g.png" $c
    files+=("$RAW/$dir/$s.g.png")
  done
  $PICS gallery "$out" "$cols" "$caps" "${files[@]}"
}

# single OUT RAWDIR SHOT [x0 y0 x1 y1] : crop and save (png or jpg by extension)
single() {
  local out=$1 dir=$2 s=$3; shift 3
  local c=${*:-0 0 1 1}
  $PICS crop "$RAW/$dir/$s.png" "$RAW/$dir/$s.s.png" $c
  case "$out" in
    *.jpg) $PICS jpg "$RAW/$dir/$s.s.png" "$out" 1400 ;;
    *) $PICS fit "$RAW/$dir/$s.s.png" "$out" 1400 ;;
  esac
}
