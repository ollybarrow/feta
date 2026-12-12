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
