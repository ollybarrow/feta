# Assembly constraints

Build a gauge stand from five separately positioned solids. The two parts of the slider must move together while the collar stays concentric with the post.

```sh
feta assembly check examples/assembly/source.json examples/assembly/mates.json
feta assembly build examples/assembly/source.json examples/assembly/mates.json -o gauge-stand
```

Use a new output directory. The assembled `scene.json` is a native Feta scene. Open `model.glb` or `preview.png` for inspection and follow `instructions.md` for the placement sequence. This example also produces `exploded.json` and `exploded.glb`. The build saves `source.json`, `plan.json` and `report.json` so you can edit the source or plan and solve again.

To raise the slider by 5 mm, change the `align` rule's `offset_mm` from -3 to 2 and rebuild from the source. The arm follows the collar. The post and top stay in place.

## Writing a plan

Native scene coordinates use **metres**. The mate plan uses **millimetres** and **degrees**, with Y up. Names match scene parts exactly. Here is the smallest plan that seats and centres the post.

```json
{
  "version": 1,
  "mates": [
    {"type": "face", "target": "post", "face": "-y", "reference": "base", "against": "+y", "gap_mm": 0},
    {"type": "concentric", "target": "post", "reference": "base", "axis": "y"}
  ]
}
```

Every rule moves a `target` relative to a `reference`. Bodies with no target rules remain fixed. The solver places references before their dependants and breaks ties by body name. Rules may appear in any order.

| Type | Operation | Axes assigned |
| --- | --- | --- |
| `face` | Bring the target's `face` to the reference's `against` plane. An optional nonnegative `gap_mm` separates them along the reference's outward normal. | One |
| `align` | Set the target centre coordinate along `axis` to the reference centre coordinate plus the signed `offset_mm` (default 0). | One |
| `concentric` | Match the two centrelines parallel to `axis` while keeping the axial position free. | Two |
| `snap` | Join two datums with a specified relative rotation. | All three and orientation |

Use `x`, `y` or `z` for an axis. Face labels are `-x`, `+x`, `-y`, `+y`, `-z`, `+z` and must face opposite directions. Faces are the support planes of world-axis-aligned mesh bounds. Centres are the midpoints of these bounds. For a native lathe, `concentric` uses the actual turn axis and requires it to be parallel to the chosen axis. For other shapes, including groups of multiple parts, the axis runs through the bounds centre.

Each axis can be assigned only once per moving body. Other coordinates and orientations stay at their source values. Use `face` and `concentric` together for a shaft seated against a plate. Use two `align` rules instead of `concentric` for an off-centre hole. Cycles, self-references and redundant or conflicting assignments fail the solve.

### Rigid groups

Add `"groups": {"slider": ["collar", "arm"]}` to the plan. Refer to `slider` to use its combined bounds or to `collar` to locate the assembly by the collar's axis. Either target moves both parts as one rigid body. Group names must be unique and distinct from part names. Members must be scene parts, each appearing once across all groups.

### Datum placement

```json
{
  "type": "snap",
  "target": "plug",
  "reference": "socket",
  "at_mm": [0, -4, 0],
  "reference_at_mm": [6, 0, 0],
  "rotation_deg": [0, 0, 90]
}
```

When the orientation is unknown, [register landmarks](landmark-registration.md) to determine the pose from corresponding 3D points. Registration produces a static scene and reports the rotation matrix and translation. Keep the mate plan for assemblies that must respond to later edits.

Measure both datum vectors from the selected bounds centres **in the source scene**, along the source world axes. A snap rotates the target around X, then Y, then Z using right-handed angles. It then inherits the solved reference body's rotation and translates the target datum onto the solved reference datum. All three vectors default to zero. A snap is the sole mate for its target body.

Translations preserve native shape definitions. Rotated lathes, section lofts, indexed meshes and boxes whose axes remain parallel to the world axes also stay native. Other rotations preserve the rendered geometry as an indexed mesh. The report lists these parts under `converted_to_mesh`.

### Exploded views and verification

For an automatic sequence use [intelligent disassembly](disassembly.md) on the solved scene. It finds straight extraction paths and exports an interactive viewer, an animated GLB and a separated scene. Use manual offsets below for an authored illustration.

An optional top-level `"explode_mm": {"slider": [0, 44, 0]}` moves the assembled slider up 44 mm in a separate view. Give one world-space translation per moving body. Children receive only their own listed translations. At least one nonzero translation enables the view.

The report maps each input mate to its solved step and measured `residual_mm`. Each step lists parts, references, one-based mate numbers and the transformation from the original scene. The three `axes` vectors are the columns of the rotation matrix. Apply the rotation to a point in millimetres, then add `offset_mm`.

The solver verifies final bounds and axes, or datum positions at mesh precision for snaps. The plan accepts 1 to 1,536 mates and an optional `tolerance_mm` from 0.0000001 to 1 (default 0.001). This threshold controls numerical error. Very small thresholds can fail when mesh coordinates round to single precision, especially far from the origin.

A passing report verifies the requested placements. Check actual contact, bore sizes, part clearances, insertion paths and manufacturing tolerances separately. Two aligned support planes can have disjoint footprints, and assembly order follows reference dependencies alone.
