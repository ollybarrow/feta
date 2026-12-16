# Parametric CAD with editable feature history

A CAD design keeps dimensions, formulas, sketches and solid operations in one JSON document. Edit a parameter once and Feta rebuilds the history in order. Each feature has its own ID, so two cuts can share a sketch or tool and you can still export either intermediate result.

![Three mounting plate variants and a grooved pulley](images/parametric-cad.png)

The lower-left plate is the original. A feature replacement gives the upper-left plate bevelled corners. The upper-right variant has a wider base and an offset boss. The lower-right pulley uses a revolved section and a circular pattern of eight cutters. The comparison render adds material colours for identification.

## Change a mounting plate

Build the CLI with `cargo build --release --locked` and put `target/release` on your PATH. You can inspect and edit a design offline with just the CLI. For solid builds, install the [Open CASCADE Python environment](cad.md#install-the-optional-cad-kernel).

Run these commands from the repository root with fresh output paths.

```sh
mkdir -p out
plate=examples/cad/parametric-plate.json
feta cad history "$plate"
feta cad edit "$plate" --set width=120 --set bore=18 --set boss_offset=8 -o out/wide.json
feta cad rebuild out/wide.json --tolerance-mm 0.025 -o out/wide
feta cad build out/wide.json --through rounds -o out/rounded-blank.step
feta cad build out/wide.json --suppress rounds -o out/square-corners.iges
```

The [plate](../examples/cad/parametric-plate.json) starts at 96 × 60 mm. Widening it to 120 mm moves the mounting holes from ±38 to ±50 mm along X, keeping their centres 10 mm from the ends. The 18 mm bore follows the boss 8 mm to the right. The finished body measures 120 × 18 × 60 mm along X, Y and Z and has a volume of about 60,564.47 mm³.

| File in `out/wide` | Use |
| --- | --- |
| `design.json` | Edit again with formulas and suppression state intact. |
| `history.json` | Review parameters, dependencies, resolved dimensions, status and per-body measurements. |
| `model.step` | Exchange precision solids with another CAD system. |
| `scene.json` | Use Feta's drawing, manufacturing, print and other export commands. |
| `model.glb` and `preview.png` | Inspect a Packed model and a transparent isometric view. |

The report measures solid volume, surface area, bounds, face count and solid count in Open CASCADE before export. Feta reads back the STEP to produce the scene, GLB and preview. The import tolerance defaults to 0.1 mm and affects these sampled artifacts. Keep `design.json` to retain the feature history. STEP and IGES transfer the geometry. [Importing](cad-import.md) another CAD file cannot recover the original design formulas.

## Author a design

This spacer has a through hole in its sketch. Its wall stays 3 mm thick as the bore changes.

```json
{
  "version": 1,
  "name": "Spacer",
  "units": "mm",
  "parameters": {
    "bore": 10,
    "wall": 3,
    "length": 12,
    "inside": {"$div":["$bore",2]},
    "outside": {"$add":["$inside","$wall"]}
  },
  "constraints": [
    {"label":"Minimum wall","left":"$wall","op":">=","right":1.2}
  ],
  "features": [
    {"id":"ring","op":"sketch","plane":"xz",
     "profile":{"type":"circle","radius_mm":"$outside"},
     "holes":[{"type":"circle","radius_mm":"$inside"}]},
    {"id":"sleeve","op":"extrude","sketch":"ring","distance_mm":"$length"}
  ],
  "outputs": ["sleeve"]
}
```

Design lengths use millimetres and Y points up. Native Feta scenes use metres. Any numeric feature field accepts a number, a `$parameter` or a [numeric expression](parameters.md#numeric-expressions). Use `--set` for literal inputs. Use an edit batch or edit the source to change a formula. Cycles, missing parameters, invalid dimensions and unknown feature fields fail before the geometry engine runs.

Optional top-level `constraints` check computed dimensions with `<`, `<=`, `>`, `>=` or `==`. A failed check reports its label and both values. Differences up to `1e-12 × max(1, |left|, |right|)` count as equal for arithmetic round-off. Specify the actual design clearance in your formulas. These checks evaluate relationships in one direction. They do not solve for missing dimensions or certify manufacturability.

## Solve a sketch

Use `feta cad solve examples/cad/solved-slide.json` to inspect the [linear slide](../examples/cad/solved-slide.json) without installing the CAD backend. The same solver runs automatically during history, edit, build, rebuild and [engineering repairs](engineering-loop.md). Top-level design constraints check global inequalities. Constraints on a sketch solve for its local point coordinates.

The example below keeps the hole centre halfway from the disc centre to its rim. Add the following feature to a design.

```json
{
  "id": "ring",
  "op": "sketch",
  "plane": "xz",
  "points_mm": {"O":[1,1],"R":[9,2],"H":[3,0]},
  "constraints": [
    {"type":"fix","points":["O"],"at_mm":[0,0]},
    {"type":"horizontal","points":["O","R"]},
    {"type":"delta_u","points":["O","R"],"value_mm":12},
    {"type":"midpoint","points":["H","O","R"]}
  ],
  "require_fully_constrained": true,
  "profile": {"type":"circle","center":"O","rim":"R"},
  "holes": [{"type":"circle","center":"H","radius_mm":2}]
}
```

The solver finds O = (0, 0), R = (12, 0) and H = (6, 0) in the local sketch plane. `points_mm` holds 1–64 point names and their initial guesses. You can use parameter expressions in guesses and dimensions. Refer to those points by name in a polygon’s `points`, a rectangle or circle’s `center`, or a circle’s `rim` together with its named centre. A rim supplies the radius. The same forms work in holes. Use at least one named point in the geometry.

Each sketch accepts up to 256 constraints. Set `type`, an ordered list of point names in `points` and, optionally, a unique `label`. Use distinct endpoints for each line. Two lines can share a vertex.

| Type | Points in order | Meaning |
| --- | --- | --- |
| `fix` | A | Pin A to `at_mm: [u,v]` |
| `horizontal`, `vertical` | A, B | Equal V or equal U, respectively |
| `coincident` | A, B | Equal U and V |
| `distance` | A, B | Length AB equals positive `value_mm` |
| `delta_u`, `delta_v` | A, B | Signed change from A to B equals `value_mm` |
| `midpoint` | M, A, B | M lies halfway between A and B |
| `on_line` | P, A, B | P lies on the infinite line AB |
| `point_line_distance` | P, A, B | Signed offset from AB equals `value_mm`, positive to the left |
| `parallel`, `perpendicular`, `equal_length` | A, B, C, D | Relate segments AB and CD |
| `angle` | A, B, C, D | Signed counterclockwise angle from AB to CD equals `value_deg` modulo 360° |

Inspect `solver` on each solved feature. It reports point coordinates, the local rank, remaining degrees of freedom, redundant equation count and residuals by constraint. The editable design keeps the original guesses and rules.

- `fully_constrained` means the local Jacobian has full column rank. Other solutions such as mirrored profiles can still exist.
- `underconstrained` leaves some motion free. Improve the starting guesses or add the missing dimensions. Set `require_fully_constrained` to `true` to reject these sketches.
- `conflict` stops the build. Inspect `error.report` for residuals and labels. The local solver uses damped least squares with a tolerance of `1e-8` mm or radians. A poor starting guess can prevent convergence even when the rules have a solution.

## Feature reference

Use 1–512 features. Each needs an `op` and a unique `id` of up to 128 bytes without a leading dollar sign. References must point to earlier features of the right kind. A sketch can drive multiple sweeps. Every solid operation creates a new result and keeps its inputs. Omit `outputs` for the last available body or list distinct body IDs explicitly. A sketch-only draft can be inspected and edited. Export requires a body.

| Operation | Fields and behaviour |
| --- | --- |
| `sketch` | One outer `profile`, optional array of `holes`, optional `plane` of `xy` (default), `xz` or `yz`, and optional 3D `origin_mm`. |
| `extrude` | `sketch` and signed, nonzero `distance_mm`. Positive moves along the positive missing axis, including +Y for `xz`. |
| `revolve` | `sketch`, local `axis` of `u` or `v` through the sketch origin, optional `angle_deg` above zero up to 360 (default). Uses the right-hand rule. The profile may touch the axis and must stay on one side. |
| [`sweep`](cad-loft.md#sweep) | `sketch`, world XYZ `path_mm` starting at the sketch origin and optional `bend_radius_mm` for tangent arcs. |
| [`loft`](cad-loft.md#loft) | Ordered `sketches` on parallel planes. Set `ruled` to true for straight spans between successive sections. |
| `box` | 3D `size_mm` and optional 3D `center_mm`. |
| `cylinder` | `radius_mm`, `height_mm`, optional base `origin_mm` and optional `axis` (default `z`). |
| `union`, `subtract`, `intersect` | Distinct body IDs in `target` and `tool`. Subtraction must remove material. |
| `hole` | `target`, 3D `center_mm`, `diameter_mm` and optional `axis` (default `z`). A blind hole starts at the centre and extends by `depth_mm` along the positive axis. Omit depth to cut through the entire body in both directions. |
| `fillet`, `chamfer` | `target` and either `radius_mm` for rounding or `distance_mm` for a bevel. An optional `axis` selects parallel straight edges. By default all edges are selected. |
| `hollow` | `target`, inward `thickness_mm` and optional `opening` such as `+y` or `-z` to remove the outermost planar faces in that direction. Omit the opening for a closed cavity. |
| `linear_pattern` | `target`, `count` and nonzero 3D translation `step_mm` between successive instances. |
| `circular_pattern` | `target`, `count`, optional `axis` (default `z`) and 3D `origin_mm`. Instances are spaced equally around a full turn. |

An omitted origin or centre defaults to zero where optional. World axes are `x`, `y` and `z`. Sketch coordinates `[u,v]` follow the two plane letters in order. Use the same profile types for outer loops and holes.

- `{"type":"rectangle","size_mm":[40,22],"center_mm":[0,0]}`
- `{"type":"circle","radius_mm":3,"center_mm":[10,0]}`
- `{"type":"polygon","points_mm":[[0,0],[6,0],[3,5]]}`

The 2D centre is optional. A polygon takes 3–1,024 points in either winding and closes automatically. Loops must be simple, with holes strictly inside the profile and clear of each other.

## Change a pattern

The [grooved pulley](../examples/cad/parametric-pulley.json) revolves a polygon and subtracts a circular pattern of cylindrical cutters. Change six ports to eight and the cutters automatically move with the rim.

```sh
feta cad rebuild examples/cad/parametric-pulley.json \
  --set diameter=96 --set bore=14 --set port_count=8 -o out/pulley
```

A pattern count includes the original and must be an integer from 2 to 128. Overlapping copies fuse. Disjoint copies form a multi-solid result that can be used as one cutting tool. A pattern accepts up to 512 solids before fusion.

## Modify the history

All four commands accept the same edit options. Feta applies an optional `--edits FILE` batch in order, sets suppression flags, rolls back through an optional body, then resolves parameters with any `--set NAME=NUMBER` overrides. Choose a new output path for every edit, build or rebuild. The input stays intact.

- `cad history` reports each feature's direct `depends_on`, parameter references and resolved inputs. `ready` means the data passed validation. Only `build` and `rebuild` test geometric feasibility.
- `--suppress ID` bypasses a modifier by passing its target through under the same ID. Suppressing a sketch, primitive, extrusion, revolution, sweep or loft removes its result. Suppress dependent operations too or change their inputs. Suppressed entries still require valid syntax, dimensions and references. Use `--enable ID` to restore an operation.
- `--through BODY` selects that body and stops there. Saving the result writes just that prefix of the history. To keep later features, retain the original design. Global parameters and constraints still apply.
- `--edits FILE` takes an object with an `edits` array of 1–512 operations. Dependency order and outputs are checked on the final graph. A replacement keeps the original ID. For `insert` or `move`, use an earlier ID for `after`, or null for the beginning.

For example, swap the plate's vertical corner rounds for a bevel with the [example edit batch](../examples/cad/plate-bevel.json).

```sh
feta cad rebuild examples/cad/parametric-plate.json \
  --edits examples/cad/plate-bevel.json -o out/bevel
```

This longer batch gives the bevel a new ID, rewires the union and exports two stages. Selecting multiple overlapping stages is useful for comparison. Select just the finished part for manufacturing.

```json
{
  "edits": [
    {"op":"parameter","name":"bevel","value":{"$div":["$thickness",4]}},
    {"op":"move","id":"boss","after":null},
    {"op":"remove","id":"rounds"},
    {"op":"insert","after":"pad","feature":{"id":"edges","op":"chamfer","target":"pad","axis":"y","distance_mm":"$bevel"}},
    {"op":"replace","id":"join","feature":{"id":"join","op":"union","target":"edges","tool":"boss"}},
    {"op":"outputs","ids":["join","mount_4"]}
  ]
}
```

The source and edit files each have an 8 MiB limit. CAD exchange files can be up to 256 MiB. A failed kernel operation identifies its feature when possible. Rebuild from an earlier body to isolate a problem. If only the sampled scene exceeds the [import limits](cad-import.md), try a larger `--tolerance-mm` or use `cad build` for the precision file alone.
