#!/bin/sh
# Run from a checkout with a signed-in Codex CLI. Only the surveyor can search.
set -eu
cd "$(dirname "$0")/../.."
inputs=benchmarks/il76
output=${1:-out/il76}
if [ "$#" -gt 1 ] || [ -z "$output" ] || [ -e "$output" ]; then
    echo "Usage: sh benchmarks/il76/run.sh [NEW_OUTPUT_DIRECTORY]" >&2
    exit 2
fi
codex login status
cargo build --release --locked --bin feta
feta="${CARGO_TARGET_DIR:-target}/release/feta"

"$feta" studio "$(cat "$inputs/brief.txt")" --research \
    --reference "$inputs/reference.png" --style "$inputs/style-example.jpg" \
    -o "$output"

"$feta" audit "$output/model.glb" "$output/measurements.json"
python3 .agents/skills/feta-glb-delivery/scripts/check_delivery.py "$output/model.glb"
check=$(mktemp -d)
trap 'rm -f "$check/rebuilt.glb"; rmdir "$check"' EXIT
"$feta" build "$output/source/scene.json" -o "$check/rebuilt.glb"
cmp "$output/model.glb" "$check/rebuilt.glb"
printf 'Verified %s/model.glb from the editable scene. See %s/status.json for the review.\n' "$output" "$output"
