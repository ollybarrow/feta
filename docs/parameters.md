# Parametric models

Keep a source scene or snapshot and a separate JSON plan. Rebuild each variant from the same source so offsets and scaling never accumulate. The same plan fields work with `feta animate` to drive both geometry and motion.

## Resize a stand

Save this as `stand.json`. Distances are in metres and Y points up.

```json
{
  "version": 1,
  "name": "stand",
  "parts": [
    {"name":"post","shape":{"type":"box","center":[0,0.5,0],"size":[0.1,1,0.1]}},
    {"name":"top","shape":{"type":"box","center":[0,1.05,0],"size":[0.4,0.1,0.4]}}
  ]
}
```

Save the plan as `height.json`. It keeps the post on the ground and the underside of the top flush with the post.

```json
{
  "parameters": {
    "height": 1,
    "half": {"$div":["$height",2]},
    "rise": {"$sub":["$height",1]}
  },
  "dimensions": [
    {"part":"post","path":"/shape/size/1","value":"$height"},
    {"part":"post","path":"/shape/center/1","value":"$half"}
  ],
  "edits": [
    {"op":"transform","select":"top","offset":[0,"$rise",0]}
  ]
}
```

```sh
feta parametric stand.json height.json --set height=1.25 -o tall.json
feta build tall.json -o tall.glb
feta parametric stand.json height.json --set height=0.75 -o short.json
feta build short.json -o short.glb
```

The tall stand has a 1.25 m post with its centre at 0.625 m and its top plate centred at 1.30 m. With a bare source scene and no groups, the output is a scene. A snapshot carries semantic groups into subsequent edits and animation.

## Bind dimensions and motion

- `parameters` maps identifiers to literal numbers, references or expressions. Repeat `--set name=value` to change several literal inputs together. Derived values update automatically. A name starts with an ASCII letter or underscore and can include digits, dots and hyphens, up to 128 characters.
- Reference a parameter as a complete JSON string such as `"$height"`. Expressions and references work anywhere a number belongs, including joint pivots, limits and key values. A hinge attached to the post could use `"pivot":[0,"$height",0]`. For a literal string beginning with a dollar sign, double the first dollar sign.
- `dimensions` writes numbers to existing fields on exact part names. Each path is a JSON Pointer relative to a part with zero-based array indices. Examples include `/shape/radii/0`, `/shape/rings/2/center/1` and `/shape/profile/3/0`. Each field can be assigned once. Use a complete `put` edit to add optional fields or replace a shape.
- `edits` runs [semantic operations](model-history.md#select-and-edit) in order **after** dimensions. Locks apply to the entire batch, including descendant groups. Keep source, plan and overrides together for a reproducible variant.
- `constraints` updates parts from other parts’ bounds after all edits. Motion plans apply the same constraints to the rest pose before animation.

## Keep parts aligned as the design changes

Use the same stand with this plan saved as `fit.json`. The plate follows the post if you change its height, width or position. The first rule places the underside of the plate on the upper face of the post. The remaining rules centre the plate on X and Z and make it four times as wide as the post.

```json
{
  "parameters": {"height": 1.25, "width": 0.12, "gap": 0},
  "dimensions": [
    {"part":"post","path":"/shape/size/1","value":"$height"},
    {"part":"post","path":"/shape/center/1","value":{"$div":["$height",2]}},
    {"part":"post","path":"/shape/size/0","value":"$width"}
  ],
  "constraints": [
    {"type":"align","target":"top","reference":"post","axis":"y","anchor":"min","reference_anchor":"max","offset":"$gap"},
    {"type":"align","target":"top","reference":"post","axis":"x"},
    {"type":"align","target":"top","reference":"post","axis":"z"},
    {"type":"match_size","target":"top","reference":"post","axis":"x","factor":4}
  ]
}
```

```sh
feta parametric stand.json fit.json --set gap=0.005 -o fitted.json
feta inspect fitted.json
```

The plate is now 0.48 m wide. Its underside sits at 1.255 m, leaving a 5 mm gap above the post.

| Rule | Effect |
| --- | --- |
| `align` | Move the target along `axis` so its `anchor` equals the reference’s `reference_anchor` plus `offset` in metres. Choose `min`, `center` or `max`. The target defaults to `center` and the reference defaults to the target’s anchor. Positive offsets move toward the positive axis. |
| `match_size` | Set the target’s extent along `axis` to the reference’s extent times `factor` plus `offset` in metres. Use `reference_axis` to read a different dimension. The default factor is 1. Both the factor and resulting length must be positive. |

Use exact part names for `target` and `reference`. Axes are world `x`, `y` or `z`. Both rules accept a number, parameter or expression for `offset`, which defaults to zero. The same inputs work for `factor`. Feta uses the authored box dimensions and measures the axis-aligned bounds of other shapes from generated triangles at float32 precision before GLB packing. With sloped or curved surfaces, aligned bounds alone do not guarantee contact.

Resizing keeps the target’s bounds centred. Boxes, ellipsoids, indexed meshes, mesh buffers and section lofts support independent axis scales. Set `"uniform":true` to preserve proportions on any shape, including lathes, ring lofts and radial patterns. This scales all three dimensions using one rule.

Feta resolves references before their dependants, regardless of list order. It sizes each target before aligning it. A target can have one alignment and one size rule per axis. A uniform size rule occupies all three axes. Feta rejects conflicting rules, reference cycles, missing parts and locked targets. A locked part can still serve as a reference.

## Numeric expressions

Use a JSON object with one operator and an array of operands, including for a single operand. Nest expressions as needed. For example, `{"$mul":["$length",{"$sin":[{"$rad":[30]}]}]}` returns half the length within floating-point precision.

| Operators | Operands |
| --- | --- |
| `$add`, `$mul`, `$min`, `$max` | One or more numbers |
| `$sub`, `$div`, `$pow`, `$hypot` | Two numbers in order |
| `$neg`, `$abs`, `$sqrt` | One number |
| `$rad`, `$deg` | Degrees to radians, radians to degrees respectively |
| `$sin`, `$cos`, `$tan` | One angle in radians |
| `$atan2` | Y then X, returns radians |
| `$clamp` | Value, lower bound, upper bound |

Calculations use finite 64-bit floating-point numbers. Keep nested expressions and unresolved dependency chains within 64 levels. Feta checks all definitions, including unused ones. It rejects cycles, missing names, invalid overrides, division by zero and non-finite results. Geometry still has to meet the limits shown by `feta schema`.
