# Check several surfaces in one pass

An agent can send one reference set per part and verify them all against the same GLB. A reviewer can open the editable scene offline, find the largest miss on each part and return a change request anchored to the measured location.

## Try the Caldera intake

Run these commands from the repository root with Python 3.10 or newer. Choose a fresh output directory.

```sh
cargo build --locked
feta="$PWD/target/debug/feta"
python3 -B examples/agents/intake.py "$feta" --grouped -o out/checked
cd out/checked
"$feta" visualize seed.json --checks checks.json -o before.html
"$feta" visualize scene.json --checks checks.json -o after.html
```

Open the files in a WebGL browser. **Surface checks** starts on the first failing part, or the first checked part if all passed.

To [inspect both revisions together](disassembly.md#compare-two-revisions), replace the two viewer commands with `"$feta" visualize scene.json --compare seed.json --checks checks.json -o review.html`. In **Compare**, select a vane and open **Surface checks** to inspect its current result.

![Caldera before revision. The selected right vane has a 2.971 mm peak error in the Packed export.](images/caldera-checks.png)

1. Select a measured part in the model, list or part menu. Use the arrows to visit checks in input order. **Isolate** hides neighbouring geometry and fits the selected part. Toggle it again to restore the assembly.
2. Press **Native max** or **Packed max** to locate the largest error on that representation. The model remains native. The dot marks the closest triangle point. A diamond shows the reference when the projected gap exceeds 9 pixels. These annotations stay visible through obstructions. Orbit or isolate the part to inspect it.
3. Switch to **Build station**, then **Change**. Describe the correction and choose **Save request**. The JSON includes the part, all other names in `lockParts`, the closest point in metres and a `surfaceCheck` with the representation, tolerance, error, zero-based index and reference, closest and delta coordinates in mm. Picking a new location replaces that measurement with your own pick.
4. Send the request and saved scene to your agent. Keep the checks file separate and rerun it after the edit. Requests do not execute automatically. **Save scene** excludes measurements, labels and the inspection camera.

The CLI computes checks on the displayed scene and its freshly decoded Packed export. A valid check file produces HTML even when a point misses. Read `verification.pass` in stdout to gate delivery. Invalid input produces no page. The page contains the scene and worst points, so treat it like the original design.

## MCP and JSON Lines

Search `discover_tools` for `verify assembly surfaces`, then request `{"name":"verify_surfaces"}`. For the [revised sleeve and base](assembly-recipes.md#try-two-revisions), save the following tool arguments as `checks.json`.

```json
{
  "checks": [
    {"name":"Base","unit":"mm","points":[[25,0,2],[3,0,2]],"tolerance":0.05},
    {"name":"Sleeve","unit":"mm","points":[[7,0,10],[3,0,12],[5,0,22]],"tolerance":0.05}
  ]
}
```

- Call `verify_surfaces` with this object. For JSON Lines, wrap the same object as `args` with `op` set to `verify_surfaces`. In MCP discovery mode (`mcp --discover`), invoke `call_tool` with `name` set to `verify_surfaces` and this object as `arguments`. The tool accepts an optional `ifRevision`. To inspect a delivered file, also supply `glbBase64` once at the top level. The CLI checks file accepts only `checks`.
- Use 1–32 distinct part names and 1–16,384 world-space reference points in total. Each group has its own length unit (default metres) and non-negative tolerance in that unit. Use Feta's imported instance names for external GLBs. The usual 8 MiB request limit includes base64 data.
- Read `pass`, `failedParts`, `partCount`, `pointCount` and `parts` in request order. Each part has the same report as [measure_surface_error](spline-surfaces.md), with `native` and `packed` or just `delivered` for a supplied GLB. The single-part tool also supports `includeSamples`.
- Every sample must be within tolerance on every checked representation. The unsigned distance is to a triangle on **that named part**. A neighbouring surface cannot satisfy the check. A pass says nothing about unsampled areas, extra material, fit under load or structural safety.

## Reproduce the comparison

Run the [intake client](../examples/agents/intake.py) again without `--grouped` in a new directory. Compare `report.json` and the GLB bytes. The [held-out view scorer](assembly-recipes.md#reproduce-the-caldera-intake-revision) works with either output.

Compared with [6f18d58](https://github.com/ollybarrow/feta/commit/6f18d582a00e73f154529ff345f0bda900bd16ac) on Linux, grouped verification for both the 5 and 8 mm revisions reduced surface requests from 16 to 2 and all MCP tool calls from 28 to 17. That includes two extra discovery calls and one extra editable scene export. Construction still takes three calls. All 2,584 point checks per file and the exported GLBs agreed. For the 5 mm revision, the base64 GLB data in the surface requests alone fell from 5,549,664 to 693,708 bytes. These counts measure requests and payload size only.

For another assembly, run `python3 -B examples/agents/display_case.py target/debug/feta --width 188 --grouped -o out/case` from the repository root. Inspect `initial` and `wider` with their own scenes and checks. Each covers six named parts and 386 points, including four bores. The two-size job took 12 calls with grouping and 18 without it. Both GLBs matched the control byte for byte.

[Open3D 0.20's RaycastingScene](https://github.com/isl-org/Open3D/blob/v0.20.0/cpp/open3d/t/geometry/RaycastingScene.h) illustrates batched closest-point queries and geometry IDs. Feta groups points by name before the search, reusing its triangle collider for each group. The client can therefore test overlapping parts independently.

## Check the comparison camera

[Onshape Compare](https://cad.onshape.com/help/Content/compare.htm) groups revision differences for inspection. The [Three.js r188 comparison example](https://github.com/mrdoob/three.js/blob/r188/examples/webgl_multiple_scenes_comparison.html) draws two scenes through a common camera with complementary scissor rectangles. Feta applies the same split to the visible model and the picking pass. The [browser test](../tests/disassembly/comparison_browser.py) checks the projection of a fixed landmark and the identity under the pointer after moving the divider.

At 890 × 720, isolating **Duct vane 1 R** at the default angle in two separate Surface checks files fitted the seed and revised geometry at 1,687 and 2,006 pixels per metre respectively. The shared review retained one projection across Before, Split and After. This changes the inspection workflow only. The intake client still used 17 MCP calls and both GLBs matched the separate-view run byte for byte.
