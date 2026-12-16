# Build precision solids and bring them back into Feta

Use `feta cad build` for CAD surfaces defined by the source dimensions. It creates Open CASCADE boundary representations, applies an optional sequence of solid operations and writes STEP or IGES. The regular [build command](exports.md) works entirely in Rust and exports the sampled triangle surfaces for every Feta shape.

For [editable feature history](parametric-cad.md), start from a single design file with sketches, dimensions, constraints and operations in millimetres. Inspect it with `feta cad history examples/cad/parametric-plate.json`. The scene and operation plan workflow below remains available for native Feta scenes.

## Install the optional CAD kernel

Build Feta with `cargo build --release --locked`. The `cad build`, `cad rebuild`, [`engineer`](engineering-loop.md), `cad import` and STEP or IGES paths of `reverse` need Python. The CLI embeds the bridge scripts. For example, with Python 3.12 on Linux or macOS, create an environment once.

```sh
python3.12 -m venv "$HOME/.local/share/feta/cad"
"$HOME/.local/share/feta/cad/bin/python" -m pip install 'cadquery-ocp==7.8.1.1.post1'
```

You can also use an existing virtual environment. Set `FETA_CAD_PYTHON` to the path of its Python executable. Feta checks that override first, then the environment above, then `python3` on PATH. On Windows it checks `Scripts/python.exe` in the environment or `python` on PATH. Python runs in isolated mode. The kernel operates locally on temporary files and has a five-minute limit per invocation. Choose a new output path. The file is published after the kernel finishes successfully.

## Build a plate with a through hole

The [scene](../examples/cad/plate.json) has an 80 × 48 mm plate that is 12 mm thick, a boss, and a cylindrical cutter. The [operation plan](../examples/cad/plate-ops.json) rounds the four vertical corners, joins the boss to the plate, then drills a 12 mm diameter through hole. Run from the repository root with the current CLI on PATH.

```sh
mkdir -p out
feta cad build examples/cad/plate.json --plan examples/cad/plate-ops.json -o out/plate.step
feta cad build examples/cad/plate.json --plan examples/cad/plate-ops.json -o out/plate.iges
feta cad import out/plate.step --tolerance-mm 0.05 -o out/plate.json
feta draw out/plate.json --view front --section-mm 0 -o out/section.pdf
feta manufacture out/plate.json --wall-mm 1
```

Check the JSON response for the number of solids and faces per output part. The STEP file in this example has one solid with 13 faces. To change the hole or the rounding, edit the source or use [parameters and constraints](parameters.md) to create a new scene and replay the plan. Keep the plan and source as the feature history. Import reconstructs supported primitives and meshes remaining faces. See [CAD import and reverse engineering](cad-import.md) for accuracy and size limits.

### Change the plate while keeping the bore centred on the boss

The [dimension plan](../examples/cad/plate-params.json) uses millimetres for the three input parameters. It converts those numbers to scene units, moves the boss relative to the plate centre, and aligns the cutter with the boss. For a 96 mm plate with a 16 mm hole 14 mm to the right of centre, run the following commands.

```sh
feta parametric examples/cad/plate.json examples/cad/plate-params.json \
  --set width_mm=96 --set boss_offset_mm=14 --set bore_mm=16 -o out/variant.json
feta cad build out/variant.json --plan examples/cad/plate-ops.json -o out/variant.step
```

## Supported source shapes

The same editable v1 scenes or snapshots used by `build` supply the dimensions, in metres with Y up. The CAD file uses millimetres. Native scene validation still applies. The CAD kernel uses the authored dimensions directly, independently of the display segment count.

- Boxes produce planar faces. Spheres use a spherical surface. Other ellipsoids use rational B-spline surfaces.
- Lathes revolve the station and radius pairs around the given axis. Include zero-radius endpoints for a solid cylinder, for example `"profile":[[0,0],[0,0.01],[0.02,0.01],[0.02,0]]`. A closed profile also encloses a solid. Other profiles remain open.
- Radial patterns place copies of supported shapes around the given axis. Copies remain distinct bodies until combined.
- For lofts, section lofts and arbitrary indexed geometry, use `feta build scene.json -o model.step` or `.iges` for faceted export. Precision mode reports the unsupported part by name. Materials, semantic groups, constraints and animation stay in the Feta source.

## Operations

Omit `--plan` to export each named part as authored. Otherwise supply a JSON object containing an `operations` array of up to 512 steps. Each step replaces `target` with its result. Boolean operations consume the tool part unless `keep_tool` is true. Order matters. Use distinct target and tool names.

| Operation | Example |
| --- | --- |
| Combine solids | `{"op":"union","target":"base","tool":"boss"}` |
| Cut a solid | `{"op":"subtract","target":"base","tool":"hole"}` |
| Keep common volume | `{"op":"intersect","target":"base","tool":"limit","keep_tool":true}` |
| Round straight edges parallel to an axis | `{"op":"fillet","target":"base","axis":"y","radius_mm":2}` |
| Make an open shell | `{"op":"hollow","target":"base","opening":"+y","thickness_mm":1.5}` |

A fillet without an axis selects all edges. An opening selects the outermost planar faces pointing in one of `+x`, `-x`, `+y`, `-y`, `+z`, `-z`. Omit it for an enclosed cavity. The offset runs inward. Start with small radii or wall thicknesses and check the result in CAD. The kernel rejects invalid operations and empty results. Shape validation alone cannot certify printability. Nested shells can change meaning when exported again as separate mesh solids.

STEP (`.step`, `.stp`) preserves product names. IGES (`.iges`, `.igs`) exchanges trimmed surfaces and a receiving tool may need to sew them into solids. The bridge limits CAD files to 256 MiB and Feta scenes and plans to 8 MiB. No CAD library is linked into the Rust binary.
