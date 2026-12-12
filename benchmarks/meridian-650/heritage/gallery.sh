#!/bin/sh
# Recreate the exploded view from an animated GLB. Requires a GPU build and FFmpeg.
set -eu
export LC_ALL=C
feta=${FETA:-target/release/feta}
clip=${1:-out/exploded/model.glb}
out=${2:-out/frames}
mkdir "$out"

# The two halves are symmetric. Sample the opening stroke and ease the camera back.
i=0
while [ "$i" -le 30 ]; do
    time=$(awk -v frame="$i" 'BEGIN { printf "%.12f", frame / 12 }')
    if [ "$i" -gt 0 ] && [ "$i" -lt 5 ]; then
        cp "$out/0.png" "$out/$i.png"
    else
        awk -v time="$time" 'BEGIN {
            t = (time - 0.34) / 1.99
            t = t < 0 ? 0 : (t > 1 ? 1 : t)
            u = t*t*(3-2*t)
            printf "{\"target\":[0,%.12f,0.731],", 0.559+0.136*u
            printf "\"toward_camera\":[1,%.12f,%.12f],", 0.26+0.14*u, 0.62-0.08*u
            printf "\"width\":%.12f}\n", 2.46+2.1*u
        }' > "$out/camera.json"
        "$feta" pose "$clip" --time "$time" -o "$out/$i.glb"
        "$feta" render "$out/$i.glb" --gpu --size 1600x960 \
            --camera "$out/camera.json" -o "$out/$i.png"
        rm "$out/$i.glb"
    fi
    if [ "$i" -gt 0 ] && [ "$i" -lt 30 ]; then
        cp "$out/$i.png" "$out/$((60-i)).png"
    fi
    i=$((i+1))
done

ffmpeg -loglevel error -framerate 12 -i "$out/%d.png" -filter_complex \
  'scale=720:432:flags=lanczos,split[a][b];[a]palettegen=max_colors=192:stats_mode=diff[p];[b][p]paletteuse=dither=bayer:bayer_scale=5:diff_mode=rectangle' \
  -loop 0 "$out/heritage.gif"
