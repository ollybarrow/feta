# Geometric construction tools

The 32 tools in the `construction` group work on supplied points, vectors and lengths. They run locally without a CAD kernel, leave the scene unchanged and accept `ifRevision`. Use [CAD tools](cad-tools.md) to turn a computed profile into an editable feature.

Use one length unit throughout a call. For example, pass millimetres to get millimetres and square millimetres back. Convert to metres before using these coordinates in a native scene. Angles are in degrees. Use `[x,y]` for sketches and `[x,y,z]` for spatial geometry.

## Try a profile inset

Send these JSON Lines to `feta serve`. In MCP, use the operation name and the contents of `args`.

```jsonl
{"op":"discover_tools","args":{"group":"construction"}}
{"op":"discover_tools","args":{"name":"geom_offset_polygon"}}
{"op":"geom_offset_polygon","args":{"vertices":[[0,0],[50,0],[50,30],[0,30]],"distance":-2}}
{"op":"geom_polygon_properties","args":{"vertices":[[2,2],[48,2],[48,28],[2,28]]}}
```

The negative offset moves each side inward by 2 mm. Pass the returned `vertices` to the measurement tool. The inset has an area of 1,196 mm² and a centroid at `[25,15]`. To try another tool, use its name in the discovery call and run the arguments in `tool.inputSchema.examples[0]`.

## Sketch geometry

| Tool | Construction |
| --- | --- |
| `geom_circumcircle` | Circle through three noncollinear points |
| `geom_incircle` | Inscribed triangle circle and contacts on AB, BC and CA |
| `geom_intersect_lines` | Infinite-line intersection and separate segment inclusion flags |
| `geom_intersect_circles` | Disjoint, tangent, secant or coincident circles and isolated intersection points |
| `geom_intersect_line_circle` | Hits ordered along the line from A toward B |
| `geom_tangents_from_point` | Circle contacts and unit tangent directions from a given point |
| `geom_common_tangents` | External and internal tangent lines with both contacts |
| `geom_fillet_corner` | Trim distance, arc endpoints, center and signed sweep for a rounded path corner |
| `geom_fit_circle` | Algebraic least-squares circle with radial RMS and maximum error |

For coincident lines or circles, inspect `kind` before using individual points. A point strictly inside a circle yields no tangents. A fillet fails if it would extend past either segment.

## Polygons

Supply a single simple boundary in either winding order. Omit the duplicate closing vertex. Interior holes and self-intersections are unsupported. The hull and bounding rectangle accept unordered points.

| Tool | Result |
| --- | --- |
| `geom_convex_hull` | Counterclockwise extreme vertices |
| `geom_bounding_rectangle` | Minimum-area enclosing rectangle, dimensions, orientation and corners |
| `geom_polygon_properties` | Area, perimeter, centroid and winding |
| `geom_point_in_polygon` | Inside, boundary or outside, nearest boundary point and signed distance, negative inside |
| `geom_clip_polygon` | Part of a convex polygon to the left of directed line AB |
| `geom_offset_polygon` | Convex polygon with mitered corners, expanded by positive distances or inset by negative distances |
| `geom_triangulate_polygon` | Triples of zero-based indices into the original vertices and total triangle area |

A clip or inset that leaves no positive area returns an empty vertex array. Insets can remove short edges.

## 3D measurements and intersections

Specify each plane with an origin and a nonzero normal. Directions are normalized internally. For a plane fit, the largest absolute component of the returned unit normal is positive.

| Tool | Result |
| --- | --- |
| `geom_fit_plane` | Orthogonal least-squares plane through the centroid with RMS and maximum residuals |
| `geom_intersect_planes` | Intersection line with unit direction or a parallel or coincident classification |
| `geom_intersect_three_planes` | Unique corner shared by three planes |
| `geom_intersect_line_plane` | Plane hit, signed travel along AB and segment membership, or parallel or coplanar classification |
| `geom_closest_lines` | Shortest connector endpoints and distance between infinite lines. Parallel lines use A as the first endpoint. |
| `geom_project_to_plane` | Orthogonal projections and signed normal distances in input order |
| `geom_intersect_plane_sphere` | Section circle, tangent point or empty result |
| `geom_trilaterate` | Zero, one or two positions at specified distances from three noncollinear anchors |

## 3D frames and paths

| Tool | Result |
| --- | --- |
| `geom_transform_frame` | Rigidly transfer points from a source frame to a target frame |
| `geom_rotate_about_axis` | Rotate points around an axis through a supplied origin using the right-hand rule |
| `geom_sample_arc` | Circular arc from start through middle to end, including major arcs |
| `geom_sample_bezier` | Uniform parameter samples of a Bézier curve with 2–32 control points |
| `geom_sample_spline` | Uniform Catmull–Rom interpolation with a specified number of segments per waypoint span |
| `geom_sample_helix` | Cylindrical helix with a signed turn count and total axial height |
| `geom_resample_polyline` | Equal travel along the original polyline, including both endpoints |
| `geom_simplify_polyline` | Douglas–Peucker reduction with retained source indices and a point-to-segment tolerance |

For a frame, pass three points in order. The first sets the origin, the second defines positive X and the third indicates the positive Y side of the XY plane. Frame spacing does not scale geometry. Both frames are right-handed.

Curve samples include both endpoints. A spline passes through each waypoint. Arc samples can fall on either side of the middle point. Increase the segment count to resolve turns and small features. Use `geom_resample_polyline` for equal travel along the sampled path, allowing for shorter chords across corners.

## Limits

Input magnitudes can reach 10⁹. A positive radius, anchor distance or simplification tolerance must exceed 10⁻⁹. Point lists and sampled paths are limited to 1,024 points each. Segment counts range from 1 through 1,023, with the total spline segment count subject to the same cap.

Calculations use double precision with a nominal 10⁻⁹ tolerance for geometric comparisons in the supplied units. Nearly parallel directions and ill-conditioned fits can produce a parallel classification or an error. Use a local origin and suitable units for very small details. Check fit residuals and sampling resolution against the design tolerance.
