#!/bin/sh
# Reproduce the reviewed export without an agent service or an input GLB.
set -eu
cd "$(dirname "$0")/../.."
inputs=benchmarks/meridian-650
out=${1:-out/meridian-650}
if [ "$#" -gt 1 ] || [ -z "$out" ] || [ -e "$out" ]; then
    echo "Usage: sh benchmarks/meridian-650/run.sh [NEW_OUTPUT_DIRECTORY]" >&2
    exit 2
fi
cargo build --release --locked --bin feta
feta="${CARGO_TARGET_DIR:-target}/release/feta"
mkdir -p "$(dirname "$out")"
mkdir "$out"
"$feta" build "$inputs/scene.json" -o "$out/model.glb"
"$feta" audit "$out/model.glb" "$inputs/measurements.json" > "$out/audit.json"
"$feta" render "$out/model.glb" -o "$out/views" --camera "$inputs/camera.json" \
    --focal "$inputs/inspection-cameras.json"
"$feta" build "$inputs/scene.json" --standard -o "$out/standard.glb"

# Keep the approved file out of the repository. Compare its fingerprint
# and verify that the explicit, full-resolution LOD agrees with the default.
"$feta" lod "$inputs/scene.json" --triangles 581366 --bytes 5000000 \
    --levels 1 --audit "$inputs/measurements.json" -o "$out/full"
cmp "$out/model.glb" "$out/full/lod0.glb"
if command -v sha256sum >/dev/null 2>&1; then
    sha256sum "$out/model.glb" "$out/standard.glb" > "$out/sha256.txt"
else
    shasum -a 256 "$out/model.glb" "$out/standard.glb" > "$out/sha256.txt"
fi
cat "$out/sha256.txt"
if ! cut -c 1-64 "$out/sha256.txt" | cmp - "$inputs/expected.sha256"; then
    echo "Different bytes from the approved macOS arm64 build. Inspect the audit and views." >&2
    exit 1
fi
printf 'Both GLBs match the reviewed motorcycle. Open %s/model.glb and %s/views/hero.png\n' "$out" "$out"
