# Parametric mechanical components

The `components` group provides 32 read-only tools for [MCP and JSON Lines](agent-interfaces.md). Each returns an editable [CAD design](parametric-cad.md), the selected body IDs in `outputs`, resolved dimensions in `parameters`, and modelling assumptions. You can create and edit designs offline. The tools leave the current scene and revision unchanged.

## Build and resize a rail

Send these lines to `feta serve`. To use MCP, call each `op` with its `args`.

```jsonl
{"op":"discover_tools","args":{"group":"components","details":true}}
{"op":"discover_tools","args":{"name":"make_mounting_rail"}}
{"op":"make_mounting_rail","args":{"width_mm":20,"height_mm":12,"margin_mm":15,"pitch_mm":25,"count":3,"bore_mm":6,"seat_mm":10,"seat_depth_mm":4}}
```

The three hole centres fall at 0, 25 and 50 mm along Z. The two 15 mm end margins bring the rail length to 80 mm. To use six holes on 30 mm centres, pass the returned `design` to `edit_feature` with `"overrides":{"pitch_mm":30,"count":6}`. Check the new `length_mm` of 180 in `cad_history`. Keep the editable design with its expressions and constraints for subsequent revisions.

- Use `discover_tools` with a tool name to get a complete example in `tool.inputSchema.examples[0]`.
- Supply all named dimensions as positive millimetres. Diameters apply to bores, stock rounds, heads and holes. Hex flats are across opposite faces. Pattern `count` includes the first member and accepts integers from 2 to 128. Fit constraints can limit the range further.
- After an infeasible edit, inspect the failed constraint label and resolved values in `error.report`. For example, reducing the rail pitch to the seat diameter makes adjacent seats touch.
- Use [`cad_build` or `cad_rebuild`](cad-tools.md#precision-exchange-and-engineering-checks) with the design and [Open CASCADE](cad.md#install-the-optional-cad-kernel) to verify the solid and obtain exact measurements. To adopt the sampled metre-based scene from `cad_rebuild`, use `load` with the current `ifRevision`.

## Choose a component

| Fastener | Geometry |
| --- | --- |
| `make_hex_bolt` | Hex head and plain under-head shank |
| `make_socket_cap_screw` | Cylindrical cap with a hex drive pocket |
| `make_hex_nut` | Through bore with 45° entry chamfers |
| `make_countersunk_washer` | Tapered screw seat above a straight bore |
| `make_standoff` | Hex body with opposing blind bores |
| `make_clevis_pin` | Headed pin with transverse retaining hole |
| `make_tubular_rivet` | Flat head and hollow tail before forming |
| `make_t_slot_nut` | Stepped slide with a centred bore |

| Rotary component | Geometry |
| --- | --- |
| `make_flanged_bushing` | Sleeve with integral thrust flange |
| `make_shaft_collar` | Stop collar with one radial fixing bore |
| `make_feed_roller` | Separate hub and replaceable tread |
| `make_roller_bearing` | Two races and a pattern of uncaged cylindrical rollers |
| `make_v_pulley` | Single groove with independently adjustable mouth and floor |
| `make_shaft_coupling` | Two bore diameters with a set screw hole at each end |
| `make_hand_knob` | Bored boss and scalloped rim |
| `make_keyed_shaft` | Stepped journal with an open-ended rectangular keyseat |

| Mount | Geometry |
| --- | --- |
| `make_angle_bracket` | Perpendicular legs with fixing holes |
| `make_clevis_bracket` | Twin ears sharing a pin bore above a drilled base |
| `make_shelf_bracket` | Horizontal flange, back and triangular stiffener |
| `make_pillow_block` | Bored housing with two mounting holes |
| `make_split_clamp` | Separate base and cap with a relief gap and aligned bolt holes |
| `make_slotted_base` | Two parallel round-ended adjustment slots |
| `make_hinge` | Two leaves with interleaved knuckles and a separate pin |
| `make_mounting_rail` | Repeating row of counterbored fixing holes |

| Fitting | Geometry |
| --- | --- |
| `make_pipe_flange` | Raised neck with a circular bolt pattern |
| `make_hose_barb` | Twin barbs on a hollow stem |
| `make_pipe_reducer` | Concentric taper with straight end lands |
| `make_pipe_elbow` | Quarter-turn annular bend |
| `make_panel_grommet` | Panel groove between two retaining lips |
| `make_rubber_foot` | Tapered foot with a floor-facing counterbore |
| `make_vibration_isolator` | Separate core and two studded plates |
| `make_saddle_clamp` | Semicircular channel between drilled tabs |

The examples describe nominal geometry. Threaded interfaces use plain cylinders. Material, thread fit, manufacturing allowances and performance ratings require separate decisions. Multiple outputs preserve separate bodies for downstream work. Their arrangement represents a static pose without motion constraints.

To check all component examples against the installed CAD backend, run `cargo test --locked --test component_tools -- --ignored`.
