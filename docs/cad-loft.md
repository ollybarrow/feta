# Lofted and swept CAD solids

A `loft` connects sketches of different sizes and shapes. A `sweep` carries one sketch along a 3D path. Both produce a new solid in a [parametric design](parametric-cad.md#feature-reference). Reuse the input sketches in later features or apply booleans, patterns and edge finishes to the result.

## Build a duct elbow

The [duct example](../examples/cad/lofted-duct.json) starts with a 50 × 34 mm rectangular outer profile and transitions to a 24 mm outside diameter circular section at Z = 28 mm. A sweep uses the same round sketch to make a tube with a 90° bend. A union joins both sections. The `wall` input gives the thickness at the two stations and along the tube. Check the intermediate loft separately for minimum wall thickness.

Run these commands from the repository root with a fresh destination. History works offline. Rebuild uses the [Open CASCADE backend](cad.md#install-the-optional-cad-kernel).

```sh
F=target/release/feta
D=examples/cad/lofted-duct.json
$F cad history "$D" --set bend=24
mkdir -p out
$F cad rebuild "$D" -o out/duct
```

With the original 20 mm bend radius, the outlet centre is at (40, 0, 64) mm. The centreline length through the sweep is 16 + 10π + 20 mm. Multiplying this length by the annulus area, 44π mm², gives a tube volume of about 9,319 mm³. Inspect the individual features and final solid in `history.json`. Changing the bend to 24 mm moves the outlet up to Z = 68 mm.

## Sweep

```json
{
  "id": "pipe",
  "op": "sweep",
  "sketch": "round",
  "path_mm": [[0,0,28],[0,0,64],[40,0,64]],
  "bend_radius_mm": 20
}
```

- Give 2–128 distinct world XYZ points in millimetres, starting at the sketch origin. The first segment must be perpendicular to the sketch plane, in either direction. Avoid reversals and paths that bring the swept surfaces back into contact.
- Omit `bend_radius_mm` or set it to zero for sharp mitred corners. A positive value replaces turns with tangent circular arcs of that centreline radius. For each turn of angle θ, both neighbouring segments must allow a trim of radius × tan(θ/2). Allow for trims at both ends of a segment.
- Leave clearance on the inside of bends. For example, a circular tube with 12 mm outer radius needs a bend radius larger than 12 mm. For offset profiles consider the distance from the path to the furthest point on the inside of the turn.

## Loft

```json
{
  "id": "adapter",
  "op": "loft",
  "sketches": ["inlet","round"],
  "ruled": false
}
```

- List 2–64 distinct earlier sketch IDs, all with the same plane orientation. The stations on the remaining axis must increase or decrease strictly. Lateral offsets are allowed.
- Leave `ruled` at its default of `false` for a smooth transition. With three or more sections, set it to `true` to connect consecutive pairs with straight rulings. Smooth sections may bulge between stations.
- Use the same number of holes at each station, in matching order. The kernel connects the first hole to the first hole and so on, then subtracts the resulting bores. Prevent crossings and check that each bore stays inside the outer profile.

These features accept parameter expressions and solved sketches. The kernel limits the sum of profile edge counts multiplied by spans to 8,192, including holes. For a loft, each loop uses its largest input edge count and each pair of successive stations forms one span. For a sweep, each straight run and circular arc forms a span.

For MCP, pass the current `design` and the corresponding `feature` object shown above to `loft` or `sweep`. Keep the returned design for the next call. Use `cad_rebuild` to check geometric feasibility and generate the model.
