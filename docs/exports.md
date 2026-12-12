# Choose an export format

| Use | Command |
| --- | --- |
| Packed, the native default | `feta build scene.json -o model.glb` |
| Standard, for core glTF 2.0 viewers | `feta build scene.json --standard -o standard.glb` |
| Editable source | `feta build scene.json -o copy.json` |

Packed keeps the original surface sampling and all named nodes. It repacks PNGs without reducing pixel precision, reuses identical streams, combines equivalent material definitions, removes unused UVs and cleans redundant geometry. Quantized attributes can change the surface slightly. The GLB requires `EXT_meshopt_compression` and typically `KHR_mesh_quantization`. Inspect the delivered file using `feta render` and `feta audit`. Use Standard for the original float attributes, viewers lacking those extensions and tools that need uncompressed input.

Native Studio, team assembly, MCP and JSON Lines use the same Packed path. Studio's explicit `--blender` mode writes Standard so the external renderer can inspect the actual deliverable. In Rust, `feta::glb::encode` and `feta::glb::packed` use Packed. Choose `feta::glb::standard` for the core encoder. GLB file summaries count the written geometry after cleanup. Inspecting the editable scene reports the source counts.

## Make a smaller GLB

Use the current checkout's release build. These commands run locally in Rust without Blender, Node or an agent service. Keep your original scene and full-resolution GLB.

### Export automatically against two budgets

For example, to ship an existing Studio model under 100,000 triangles and 1,000,000 bytes per file, run this from its project folder with Feta on your PATH.

```sh
feta lod source/scene.json --triangles 99999 --bytes 999999 \
  --levels 2 --audit measurements.json -o levels
feta render levels/lod0.glb --camera source/camera.json -o lod0-views
```

- Both limits are **inclusive**. Feta counts triangles after cleanup and measures the whole GLB, including embedded textures and metadata. The output directory must be new. Use the default single level if you only need one asset.
- `--levels 1..4` builds separate files from the original scene. Each additional level targets at most 85% of the previous file's triangle count. The application chooses which GLB to load.
- The exporter adjusts sampling along construction curves and regular surface grids. It then rebuilds triangle meshes with quadric-error edge contractions that check seams, face direction, UV orientation and part extrema. This produces static triangles and does not generate animation-ready quad loops.
- Feta transfers high-resolution surface normals to up to four eligible opaque parts. It requires matching, unambiguous UVs, retains existing normal maps and checks that the filtered bake reduces sampled normal error. Use `--bake-size 16..256` for the square map width in pixels (64 by default) or `0` to disable baking.
- Compact packing reuses identical attribute streams, quantizes geometry and tries lossless PNG repacking first. If needed, it can approximate RGB colours in larger base-colour and metallic-roughness maps. Image dimensions, alpha values and normal-map pixels are preserved. Check `reduced_palette` in `manifest.json`.
- Feta reopens each GLB, verifies the named nodes and optionally runs the original `--audit` plan. The manifest records attempts, sampling targets, final counts, texture bytes, baked parts and audit paths. If no compliant set is found in the bounded search, it reports an error before publishing. Try fewer levels or a larger budget.
- Inspect the saved GLBs from the same cameras. Thin fittings can lose contact, lettering can move and curves can show facets even after a passing audit. The chord target only controls local sampling. Viewers must support the reported glTF extensions, usually `EXT_meshopt_compression` and `KHR_mesh_quantization`.

### Control each stage separately

```sh
FETA="$PWD/target/release/feta"
mkdir -p out
"$FETA" simplify examples/cart.json --chord-mm 1 -o out/light.json
"$FETA" build out/light.json --standard -o out/raw.glb
"$FETA" optimize out/raw.glb -o out/clean.glb
"$FETA" optimize out/raw.glb --meshopt -o out/packed.glb
"$FETA" audit out/packed.glb examples/cart-measurements.json
"$FETA" render out/packed.glb -o out/packed-views
```

- **Fewer triangles** — `simplify` resamples curves, section lofts and eligible rectangular mesh patches in an editable scene. It leaves arbitrary triangle soups alone. `--chord-mm` is a local sampling target in millimeters. Larger values trade detail for fewer triangles. Check silhouettes and joins because this setting cannot bound total surface deviation. Repeat `--keep NAME` to leave selected parts unchanged.
- **Mesh cleanup** — `optimize` works on an existing static GLB. It welds identical vertex records within a primitive, discards unused vertices and zero-area triangles, merges identical material definitions and repacks the buffers. It preserves named parts, UV seams, hard normals and opposite faces. Blended layers retain order and multiplicity. Other primitives also get duplicate-face removal and vertex-cache optimization. This does not fill holes, repair disconnected parts or guarantee a watertight mesh.
- **Smaller downloads** — Add `--meshopt` for a delivery copy with quantized attributes and compressed geometry. This mode discards unreferenced UV channels and keeps embedded image bytes. Use `--keep-positions NAME` for full-precision coordinates on a named mesh or node that would otherwise be quantized. Repeat the flag for additional parts. Viewers need `EXT_meshopt_compression` and usually `KHR_mesh_quantization`. Keep the standard GLB for other viewers. Small or texture-heavy models may see little benefit.

For full detail, use the default `build` directly. Only run `optimize` on a Standard or other uncompressed input. To change packing options, rebuild from the editable scene with `--standard` first. Use a core glTF 2.0 GLB with static triangles and embedded buffer-view images. Skins, animations, morph targets, sparse accessors and extension-bearing input are unsupported. Feta can render and audit its own packed output. Its reader handles the meshopt stream modes and strides Feta emits, including unfiltered vertex and triangle streams. It does not implement every third-party meshopt filter.

The codec and vertex-cache optimizer use [meshopt-rs](https://github.com/yzsolt/meshopt-rs), a Rust port of [meshoptimizer](https://github.com/zeux/meshoptimizer). See the [license notices](../THIRD_PARTY.md).
