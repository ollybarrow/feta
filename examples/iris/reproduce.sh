#!/bin/sh
# Run from the directory containing scene.json, plan.json and camera.json.
# Pass an unused output directory. Set FETA to the GPU-enabled CLI.
set -eu
feta=${FETA:-feta}
out=${1:-rendered}
mkdir "$out"
"$feta" animate scene.json plan.json -o "$out/rig"
i=0
while [ "$i" -lt 60 ]; do
  time=$(printf '%d.%02d' "$((i/25))" "$((4*(i%25)))")
  "$feta" pose "$out/rig/model.glb" --time "$time" -o "$out/$i.glb"
  "$feta" render "$out/$i.glb" --gpu --camera camera.json --rotate 33 \
    --size 864x540 -o "$out/$i.png"
  i=$((i+1))
done
ffmpeg -loglevel error -framerate 25 -i "$out/%d.png" -filter_complex \
  'scale=432:270:flags=lanczos,split[a][b];[a]palettegen=stats_mode=full:max_colors=192[p];[b][p]paletteuse=dither=bayer:bayer_scale=4:diff_mode=rectangle' \
  -loop 0 "$out/iris.gif"
