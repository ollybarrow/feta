# Match a mounting pattern

“Match this replacement bezel to all four posts. Add 0.2 mm to each hole radius and keep the screen opening fixed.”

Point at the blank plate in [Build station](disassembly.md#present-and-edit-a-model) or name it in the request. The host agent identifies the reference parts and uses `scene_transfer_holes`. The recipe stores names, so an agent can replay it against a new blank when the hardware moves. The resulting plate has an editable profile. The plate itself does not track later moves automatically.

## Agent workflow

Search for “transfer holes” with [MCP discovery](agent-interfaces.md#mcp). For a read-only preview on a loaded scene, use the part names and revision from the reviewed source.

```json
{
  "name": "scene_transfer_holes",
  "arguments": {
    "parts": ["Bezel"],
    "fromParts": ["Post 1", "Post 2", "Post 3", "Post 4"],
    "radialClearanceMm": 0.2,
    "ifRevision": 1
  }
}
```

- Supply one target. A box becomes a rectangular profile extrusion with the same bounds. An existing extrusion retains its origin, signed depth, plane, outline, tolerance and previous cuts. The engine converts world centres into local sketch coordinates.
- Name one or more distinct references. Each contributes every circular through hole in a native profile extrusion, or the single bore of a straight sleeve with a rectangular closed lathe section. Other cutout types such as slots are skipped. Each source must contribute at least one bore. The limit is 32 new holes in total.
- The axes must be parallel to a common world axis, perpendicular to the target sketch. Opposite directions work. This projects along whole axes regardless of distance. The agent must choose which hardware belongs to the pattern. Tilted axes, unavailable profiles, self-reference, overlapping or existing holes at the same location and cuts outside the plate fail.
- The optional `radialClearanceMm` adds a nonnegative allowance to the **nominal radius**. It defaults to zero. A 4.4 mm bore plus 0.2 mm radial allowance produces a 4.8 mm design diameter.

For a guarded revision, put the operation in a [model recipe](model-recipes.md), lock every other part, and set `ifRevision` on the enclosing transaction. Check a dry run before committing. On a new layout, confirm the intent and the references again and bind a fresh request to the corresponding source. Never replay on an already drilled copy.

## What the checks mean

Read `holeTransfer` on the preview or recipe step. Each hole reports the reference name, centre in metres at the target mid-plane, nominal diameters in mm and the open radii of the native and decoded Packed target. For each mesh Feta projects all target triangles onto the sketch. The closest projected triangle determines how large a centred cylinder can pass through that part. A triangle covering the centre blocks passage. Feta also checks 32 points at each of three depths against the walls. The worst radius or sampled distance error must be at most 0.05 mm.

The [agent example](../examples/agents/transfer_holes.py) checks the actual assembly GLB with 16 mid-depth witnesses per hole from `holeTransfer.check`. These sparse samples can land on polygon vertices. The summary’s `maxErrorMm` includes the open radius check as well as the wall samples. The reported radii are for the target alone. Faceting and compression affect the available opening. Inspect the measured values and check [fit and interference](spatial-tools.md) separately. The operation cannot establish thread engagement, fastener strength or fabrication tolerances.

A connected agent interprets the request. The offline viewer provides a pick and a comparison. With the matching saved scene, the host can use `--from-viewer` to verify a fresh pick and bind the source digest and revision. The pin alone cannot prove the identity of the file. The example runs in an isolated MCP session.

For a paper layout, request a [full-size drill template](drill-template.md) from the committed target. Regenerate the PDF after every pattern change.

## Reproduce the benchmark

Anthropic’s [21 December 2026 LED enclosure example](https://claude.com/resources/articles/claude-3d-builds) and [Change workflow](https://support.claude.com/en/articles/19151300-get-started-with-claude-3d-builds) inspired the part selection and revision. We added a mounting pattern that must follow new hardware positions. [Onshape’s hole operation](https://cad.onshape.com/FsDoc/library.html#opHole-Context-Id-map) also distinguishes hole references from the parts being cut. Measurements below compare Feta with a fixed-coordinate edit on [8125be5](https://github.com/ollybarrow/feta/commit/8125be5a726e0366ae7778859f81bdeea57e4df2). We did not run Claude.

These developer commands exercise the [two assembly fixtures](../tests/modelling_tools/mount_pattern.py). The first run uses literal locations. The second stores one recipe per assembly, moves the references and replays each recipe unchanged on a fresh target. Both runs check the exported walls against independent drawing dimensions. The example also rejects a stale replay.

```sh
cargo build --locked
feta="$PWD/target/debug/feta"
python3 -B tests/modelling_tools/mount_pattern.py "$feta" --control
python3 -B tests/modelling_tools/mount_pattern.py "$feta" -o patterns
python3 -B examples/agents/transfer_holes.py "$feta" patterns/Bezel-4/scene.json \
  patterns/Bezel-4/request.json --recipe patterns/Bezel-0/recipe.json -o revised
```

Open `revised/review.html` for the assembly or `revised/detail.html` for the part. The folder includes the checked GLB, editable scene, request, recipe and report. To repeat with a calibrated display, add `--display PATH` to both benchmark commands using the same [calibrated display scene](../examples/agents/calibrate.py) in metres.

Each case saves `wall-report.json` with independent distances at 96 angles and three depths per bore when an output folder is specified. The control passes both original layouts. On the revised layouts each reference shifts 4 mm. Peak wall distances on the reopened GLBs for the 187.4 mm display and the index rail were as follows.

| Target | Independent points | Fixed coordinates | Named references |
| --- | ---: | ---: | ---: |
| Bezel, four posts | 1,152 | 1.250 mm | 0.0074 mm |
| Backing, two rail bores | 576 | 3.393 mm | 0.0079 mm |

All 5,276 decoded vertex positions across the 19 locked parts were unchanged in the revised assemblies. The control could also be corrected by reading all reference features again and replacing the plate’s cut list with newly computed coordinates. The named recipe keeps that calculation inside the engine.
