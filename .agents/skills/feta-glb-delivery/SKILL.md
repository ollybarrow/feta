---
name: feta-glb-delivery
description: Finish and verify a portable Feta GLB, its editable source, and any requested render or offline viewer. Use for model handoff, UV and material finishing, or mismatches between the preview and delivered file.
---

# Feta GLB delivery

Keep the editable scene, preview and export on the same revision. For native scenes, run `feta inspect scene.json`, `feta preview scene.json -o preview.png` and `feta build scene.json -o model.glb`. With MCP, export both GLB and JSON in the same live session and decode the returned artifact bytes on the caller's filesystem. Feta works in metres with Y up.

The default Packed GLB uses full surface sampling, losslessly repacked images and quantized attributes. It requires meshopt support. Use `feta render` and `feta audit` on that file. Deliver it without any extra simplification unless the user asks for a tighter budget. For a core glTF 2.0 fallback, run `feta build scene.json --standard -o standard.glb` or request `{"format":"glb","standard":true}`. Explicit Studio `--blender` runs already use Standard. The [Meridian 650 benchmark](../../../benchmarks/meridian-650/) verifies both encodings against the approved files.

## Choose the finish and lighting

Try a [native material preset](../../../docs/materials.md) for the closest surface. Override pigment, roughness and wear by part. Automatic maps cover untextured geometry. Supply UVs for aligned labels, controlled seams and oriented grain. Keep the recipe in the editable scene. A recovered GLB can preserve the baked maps and clearcoat factors.

Run `feta render model.glb --studio -o proof.png` to check the export, or request `preview` with `studio: true` in MCP. An optional GPU build adds `--gpu` for quick PNGs and `--interactive` for orbit. For a finished shot use `feta render model.glb --studio --photoreal --4k -o hero.png`. Save the [lighting and camera settings](../../../docs/rendering.md), including any external HDR map, with the scene. Use the same exposure for comparisons. Check bright metal, deep shadows, clearcoat and fine printed marks at full scale.

## Finish the surface when the brief calls for it

Feta's native exporter keeps named nodes, vertex normals and material assignments. Packed can share equivalent materials across parts. Check `feta schema` for the installed version. Flat-color and graphic styles can use this directly. When the requested look needs UVs, textured enamel, transparent glass or surface relief, keep that work in a reproducible project finishing step. Preserve stable part names and real-world units through assembly. Record what the finishing code adds and which external tools it uses.

- Place texture islands on the exported triangles. A swept loft's cross-section rotates with its path. A projection based on nominal rings can miss the actual surface. Duplicate vertices across wrap seams and provide a gutter around atlas islands. Check lettering on both sides and corners under minification.
- Give silhouette, openings and deep recesses physical geometry when parallax matters. Use color and roughness for flush printing, paint and wear. Add a tangent-space normal map if shallow details should catch grazing light. Use sRGB for base color and linear data for normals and packed PBR maps. The metallic-roughness texture uses green for roughness and blue for metallic. A shared occlusion map uses red when also bound to `occlusionTexture`. [glTF 2.0 materials](https://registry.khronos.org/glTF/specs/2.0/glTF-2.0.html#materials)
- Build window apertures and pane boundaries from a shared outline. Options include an actual mesh opening or masked opaque skin with a clipped pane immediately behind it. Keep gaskets opaque, leave frame widths in physical units and confine transparent geometry to the glass. Inspect a front view and a grazing view for coincident faces, protruding contents and glass sorting. For a solid stylized object, painted windows may fit the brief.

## Meet an automatic delivery budget

Run `feta lod source/scene.json --triangles 99999 --bytes 999999 --levels 2 --audit measurements.json -o NEW_DIR` from an accepted Studio project. Both limits apply inclusively to each complete GLB. Set the actual limits for the brief. Omit `--levels` for one level and omit `--audit` only when there is no plan. If asked for an autonomous result, keep the scene and measurements unchanged. Report infeasible limits or failed reviews.

The Rust exporter adaptively samples geometry, retopologizes triangle meshes, bakes selected normal maps and builds 1–4 levels from the master. It neither produces quad loops nor repairs the original model. Use `--bake-size 0` to disable baking. Read `manifest.json` for exact counts, texture changes and baked parts. Verify each named node and render the saved files at the same framing as the original. Check thin features, spokes, gauges, small joints and ground contacts explicitly. Disclose visual differences even when dimensions pass. Keep the portable full-detail GLB for close-ups and viewers without meshopt support.

## Reduce triangles and file size separately

Keep the accepted source and GLB. Use new output paths. For a lower triangle count, run `feta simplify source/scene.json --chord-mm 0.5 -o light.json`, then `feta build light.json --standard -o raw.glb`. Choose the local sampling target in millimeters for the subject and camera distance. Inspect lettering, circular edges, ground contacts and small joints. Decrease the target or repeat `--keep NAME` for sensitive parts. To retain the original tessellation, supply a Standard GLB as input to the next commands. An already Packed GLB cannot be passed through `optimize` again.

Run `feta optimize raw.glb -o clean.glb` for ordinary static GLB cleanup. Run `feta optimize raw.glb --meshopt -o packed.glb` for a smaller delivery copy. The packed copy trades precision for space. Repeat `--keep-positions NAME` on contact-critical parts to retain their coordinates. Keep the smaller file only after checking actual bytes. Report triangles separately. Exact cleanup may remove very few faces from a clean scene.

Repeat the same audit, render and inspection cameras on each delivered file. Match names, materials, image content, seams, mounts and silhouettes to the accepted build. A passing dimension plan alone can miss a detached bracket. Supply a standard fallback whenever receiver support for meshopt and mesh quantization is uncertain. For a packed viewer, include the decoder offline and test the exact downloaded bytes. A validator that reports an unsupported extension needs a second check after independent decoding.

## Deliver a recovered model

Run [reverse engineering](../../../docs/reverse.md) on the original static file. Review both the native fit and final Packed gaps, retained bodies and UV seams. Rebuild `scene.json` and compare the bytes with `model.glb`. Test one requested edit using `snapshot.json` and the controls in the report, then confirm unaffected parts stayed put. Hand off the scene, parameter plan, report and original alongside the edited version.

## Deliver motion

For an unrigged model, use [automatic mechanical understanding](../../../docs/mechanics.md) with `feta understand input.glb -o study`. Review `assembly.json` and the part selectors in `proposal.json`. Confirm hubcaps, tread and spokes rotate together while fixed axles stay attached to their supports. Check both steering extrema for floating hardware. Preserve the imported `study/source.glb` for replay. A negative result or a failed motion test has no animated deliverable.

For a rigged model, keep the original source and [motion plan](../../../docs/motion.md). Export with `feta animate`. A fresh static build would discard the clip. Load the actual animation in a player, scrub across turns and reversals, and sample at least two extremes with `feta pose` for native renders. Verify moving parts stay attached, stationary parts stay put and the seam closes for loops. Inspect the attempts and limits in `report.json`. Replay the accepted `motion.json` against the original source and compare output bytes. State which clearances were sampled and avoid claims about unsampled contacts.

## Verify the delivered revision

Open the exact exported GLB independently under neutral lighting with `feta render model.glb -o views --camera camera.json`. Use the scene's optional `material` and UVs to keep PBR finishes editable in Feta. Compare a reference-matched view for silhouette and landmark placement, then rotate off-axis to check depth, seams, interior clearance and reflections. Inspect both the full object and the intended close-up. If the project adds materials after Feta's preview stage, render the handoff image from the finished GLB.

For a native Studio run, repeat `feta audit model.glb measurements.json` on the delivery file. Compare the report to the accepted round’s `audit.json`. Verify the underside and close-up support views when present. Keep the frozen plan, review and source together. If Studio stopped with unresolved measurements or visual issues, describe the last candidate as unapproved.

Run a conforming glTF validator on the final binary when checking interoperability. Resolve errors and inspect warnings in context. The bundled Python helper reports mesh and material information, catches invalid container lengths, enumerates external buffer/image URIs and checks an optional offline viewer's embedded model against the file. It runs with the Python standard library. Paths below are relative to the skill directory. [Khronos glTF Validator](https://github.com/KhronosGroup/glTF-Validator)

```sh
python3 scripts/check_delivery.py path/to/model.glb
python3 scripts/check_delivery.py path/to/model.glb --viewer path/to/orbit.html
```

The optional viewer check reads raw base64 from a `<script id="model-data">` element. Use `--script-id` for a different element ID. For a viewer using another embedding format, compare its decoded GLB bytes directly. Open the HTML with networking disabled in a fresh browser context, confirm visible geometry and materials, and exercise orbit, pan and zoom. Embedded GLB bytes alone do not cover renderer code, environment maps or decoder downloads.

For handoff, include the GLB and editable Feta source. Where the finish depends on additional scene layers, paint or build code, include them and the reproduction command with dependencies. Rebuild from the package in a clean directory. Use byte equality for a deterministic build or compare geometry, materials and rendered views where the encoder writes changing metadata. Link only the matching deliverables and state any visible approximation or unverified target that affects the brief.
