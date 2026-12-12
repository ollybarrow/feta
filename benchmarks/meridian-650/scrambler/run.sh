#!/bin/sh
# Recreate both bikes from the touring scene and the recorded edits.
set -eu
cd "$(dirname "$0")/../../.."
base=benchmarks/meridian-650
inputs=$base/scrambler
out=${1-out/meridian-650-scrambler}
if [ "$#" -gt 1 ] || [ -z "$out" ] || [ -e "$out" ]; then
    echo "Usage: sh $inputs/run.sh [NEW_OUTPUT_DIRECTORY]" >&2
    exit 2
fi
case "$out" in -*) out=./$out ;; esac
cargo build --release --locked --offline --bin feta
feta="${CARGO_TARGET_DIR:-target}/release/feta"
mkdir -p "$(dirname "$out")"
mkdir "$out"

bike=$out/bike
"$feta" init "$base/scene.json" -o "$bike"
"$feta" branch "$bike" scrambler
for patch in "$inputs"/edits/*.json; do
    "$feta" edit "$bike" scrambler "$patch"
done
"$feta" log "$bike" scrambler > "$out/history.json"
"$feta" diff "$bike" main scrambler > "$out/diff.json"
"$feta" export "$bike" main -o "$out/original.glb"
"$feta" export "$bike" scrambler -o "$out/scene.json"
"$feta" export "$bike" scrambler -o "$out/model.glb"
"$feta" audit "$out/model.glb" "$inputs/measurements.json" > "$out/audit.json"
"$feta" render "$out/model.glb" -o "$out/views" --camera "$inputs/camera.json" \
    --focal "$inputs/inspection-cameras.json"

# Check main after replay against the touring benchmark's first (Packed) digest.
(
    cd "$out"
    if command -v sha256sum >/dev/null 2>&1; then
        sha256sum original.glb model.glb
    else
        shasum -a 256 original.glb model.glb
    fi
) > "$out/sha256.txt"
cat "$out/sha256.txt"
expected=$(
    head -n 1 "$base/expected.sha256"
    cat "$inputs/expected.sha256"
)
if [ "$(cut -c 1-64 "$out/sha256.txt")" != "$expected" ]; then
    echo "Different bytes from the macOS arm64 reference. Inspect the audit and views." >&2
    exit 1
fi
printf 'Both GLBs matched and the scrambler audit passed. Open %s/views/board.png\n' "$out"
