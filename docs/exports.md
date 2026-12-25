# Choose an export format

| Use | Command |
| --- | --- |
| Packed, the native default | `feta build scene.json -o model.glb` |
| Standard, for core glTF 2.0 viewers | `feta build scene.json --standard -o standard.glb` |
| [Switchable finishes](looks.md) | `feta build scene.json --looks plan.json -o product.glb` |
| Faceted STEP for CAD, in millimetres | `feta build scene.json -o model.step` |
| Binary STL for slicers, in millimetres | `feta build scene.json -o model.stl` |
| Wavefront OBJ for mesh editors, in metres | `feta build scene.json -o model.obj` |
| [3MF assembly](printing-formats.md) with base colours, Z up, millimetres | `feta build scene.json -o model.3mf` |
| [Full-scale plate set](print-plates.md) with one checked 3MF per bed | MCP `print_plates` |
| [Positioned print plate](printing.md) with settings, checks and layer preview | `feta print prepare scene.json -o print-job` |
| [Binary PLY](printing-formats.md) with vertex colours, metres | `feta build scene.json -o model.ply` |
| [USDZ](asset-formats.md) for AR viewers | `feta build scene.json -o model.usdz` |
| [ASCII FBX](asset-formats.md) for static assets | `feta build scene.json -o model.fbx` |
| [Animated FBX](asset-formats.md#include-motion) for motion plans | `feta animate scene.json plan.json --fbx -o clip` |
| IGES triangle surfaces, millimetres | `feta build scene.json -o model.iges` |
| [Front view at 1:1](drawings.md), millimetres | `feta build scene.json -o front.dxf` |
| [Dimensioned A3 sheet](drawings.md) | `feta build scene.json -o sheet.pdf` or `-o sheet.svg` |
| [Precision STEP or IGES](cad.md) for supported shapes | `feta cad build scene.json -o part.step` |
| Editable source | `feta build scene.json -o copy.json` |

The output extension selects the format. Use `--standard` only with GLB. Keep the scene JSON for edits and the GLB for materials and textures.

## Export several formats together

```sh
feta batch examples/cart.json --formats glb,json,3mf,ply,usdz,fbx,dxf,svg,pdf,iges,step,stl,obj -o cart-files
```

Choose a new directory. Feta loads the scene once, encodes each requested format using the default `build` settings and publishes the directory with a `manifest.json` listing file names, MIME types and byte counts. A failed encoder leaves the destination unpublished. Aliases use the canonical file name, so choose only one of `igs` and `iges`, or `stp` and `step`. To make a dimensioned DXF sheet or a cut through the model, use [draw](drawings.md). For solid operations and analytic surfaces use [cad build](cad.md).

## Send geometry to CAD, a slicer or a mesh editor

The exchange writers accept up to 2,000,000 source triangles per scene, subject to individual file limits. STEP, IGES, STL and OBJ preserve Y-up axes and part positions and omit materials and textures.

- **STEP** (`.step` or `.stp`) writes a named AP214 product for each part. Feta joins seams at identical positions within a part and orients the faces of each shell consistently. Closed shells become faceted solids, and open sheets remain surfaces. Nested shells become separate solids, so check cavities in CAD. Feta rejects ambiguous edges shared by more than two faces and skips self-intersection checks. Curves retain their facets and dense models can produce large files. The export contains no parametric feature history.
- **IGES** (`.iges` or `.igs`) writes each triangle as a bilinear type 128 surface, with a separate level for each part. The seven-digit parameter sequence limit allows 1,428,571 triangles. Use [precision CAD](cad.md) for smooth surfaces.
- **STL** combines the parts into one triangle list without names. Feta leaves gaps and overlaps in place. Choose millimetres in the slicer and check scale, orientation and watertightness before printing.
- **OBJ** keeps separate named objects, vertex normals and available UVs in one file. Feta replaces `#` and `\` in object names and resolves resulting name collisions. Choose metres on import.

**Print preparation** accepts scenes and existing meshes, including [3MF](printing-formats.md#import-a-3mf-model). It writes Z-up plate files in millimetres to a new directory. Use [`print estimate`](printing.md) to check fit and material use without writing files, or call [`print` from MCP or JSON Lines](agent-interfaces.md#estimate-a-print-or-prepare-a-plate).

Use the same extensions for a [saved revision](model-history.md#start-a-design-branch), [team assembly](studio.md#build-with-an-agent-team) or [Studio checkpoint](live.md#work-without-a-display). Request bytes through [MCP or JSON Lines](agent-interfaces.md#mcp). In Rust, call `feta::exchange::Format::Step.encode(&session.meshes())` or use `Format::from_extension` to choose a writer.

## Choose a GLB profile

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
