# CAD profile tools

The 32 tools in the `profiles` group generate editable sketches for [CAD](cad-tools.md). They work offline through [MCP and JSON Lines](agent-interfaces.md). Call `discover_tools` with `{"group":"profiles","details":true}` for the list or `{"name":"profile_box_tube"}` for a schema. Each tool has a runnable example at `tool.inputSchema.examples[0]`.

## Make a hollow rail

Send the following to `feta serve`. For MCP, use the value of `op` as the tool name and supply the contents of `args`.

```jsonl
{"op":"profile_box_tube","args":{"id":"section","plane":"xz","width_mm":50,"height_mm":30,"wall_mm":2}}
```

The 50 × 30 mm rectangle contains a 46 × 26 mm opening. The reply reports `measurements.area_mm2` of 304 and `measurements.perimeter_mm` of 304, including the inner edges. Pass the returned `design` to `extrude` with `"feature":{"id":"rail","sketch":"section","distance_mm":250}`. This creates a 250 mm rail along positive Y with an expected volume of 76,000 mm³. Use `cad_rebuild` with [Open CASCADE](cad.md#install-the-optional-cad-kernel) to verify the solid.

To make a native rail without a CAD worker, pass the same `feature.resolved` as `sketch` to [`extrude_profile`](profile-extrusion.md) with `name` set to `rail` and `distance_mm` set to 250. Inspect the proposed part and apply it with `put`. Resolved polygons preserve the straight edges from the recipe.

## Position and edit a sketch

- Lengths use millimetres and angles use degrees. Coordinates U and V follow the letters of `plane`, which defaults to `xy` and also accepts `xz` or `yz`. Set `origin_mm` to a world XYZ position, default `[0,0,0]`.
- Omit `design` for a fresh draft. To append a sketch, supply the current design and a unique `id` (default `outline`). The history is validated and the native scene stays unchanged. The reply includes `design`, `feature.resolved` and `outputs`.
- Keep `recipe` alongside your design. It contains the operation and arguments for regenerating the sketch, excluding any input design and revision guard. The CAD document stores numeric contours. To change the rail's wall, set `recipe.args.wall_mm` to 3 and rerun the recipe. Use `edit_feature` on the rail design with a `replace` edit targeting `section` and the new `feature.resolved` as its `feature`. The extrusion keeps its reference.

## Choose a profile

| Use | Tools | Geometry |
| --- | --- | --- |
| Structural extrusions | `profile_i_beam`, `profile_tee`, `profile_channel`, `profile_angle`, `profile_z_section`, `profile_hat_channel`, `profile_box_tube` | Sharp corners, overall width and height. Channels open along positive U. The Z section centers the web. |
| Rails and cooling | `profile_dovetail_rail`, `profile_t_slot`, `profile_heat_sink` | Undercuts and fins run along the extrusion direction. |
| Mounting cutouts | `profile_rounded_slot`, `profile_arc_slot`, `profile_keyhole` | A straight slot takes overall length. A curved slot takes centerline radius. The keyhole origin is at the head center. For an assembly with fixed screws, [fit the slots directly](fit-keyholes.md). |
| Outlines | `profile_arch`, `profile_rounded_rectangle`, `profile_ellipse`, `profile_regular_polygon`, `profile_sector` | Arch span is clear width. Polygon size is twice the apothem. Sectors start on positive U. |
| Hubs and seals | `profile_d_shaft`, `profile_keyed_bore`, `profile_gasket` | The flat and keyway face positive U. The gasket has an obround opening. |
| Mounts | `profile_eye_lug`, `profile_gusset`, `profile_flange` | Eye with a foot, two-hole triangle or four-hole rectangular flange with a central bore. |
| Panel patterns | `profile_honeycomb`, `profile_vent`, `profile_perforated_panel`, `profile_finger_joint` | Border measures material outside the pattern. Finger clearance applies to each side and the bottom of each socket. |
| Rotary and linear layouts | `profile_spoked_wheel`, `profile_involute_gear`, `profile_rack`, `profile_spiral` | Gear and rack share a 20° pressure angle and module. Spiral width is radial. |

A cutout profile produces the shape of the opening. To use it as a hole in a larger sketch, copy `feature.resolved.profile` into the larger sketch's `holes` array and position both contours in the same local coordinates.

## Accuracy

Complete circles remain analytic. Other circular arcs use straight chords spanning at most 5° each. The maximum inward deviation of a chord is about 0.000952 times its radius. Ellipses use 96 samples, spirals use 60 per turn and gear flanks use four intervals each. The reported measurements follow the actual sketch edges and subtract all voids from area. The gear uses radial extensions below the base circle and omits cutter fillets and backlash. Check fits and tooth geometry before fabrication.
