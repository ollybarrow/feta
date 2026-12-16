# 3D printing design tools

The `print_design` group has 26 tools for filament and resin processes. These tools use the inputs you supply. They leave the current scene untouched and send no commands to a printer. Use [manufacture and print inspection](fabrication-tools.md) for geometry checks and the existing `print` operation for the actual model.

## Size a clearance and print a test strip

A nominal 8 mm shaft prints 0.04 mm oversize. The bore prints 0.08 mm undersize. Each diameter also varies by ±0.05 mm. The smallest acceptable gap is 0.2 mm across the diameter. Try the following in `feta serve` or [MCP](agent-interfaces.md#mcp).

```jsonl
{"op":"discover_tools","args":{"group":"print_design","details":true,"limit":5}}
{"op":"print_fit_allowance","args":{"shaftMm":8,"shaftBiasMm":0.04,"holeBiasMm":-0.08,"shaftToleranceMm":0.05,"holeToleranceMm":0.05,"minGapMm":0.2}}
{"op":"print_hole_gauge","args":{"startMm":8.22,"stepMm":0.1,"samples":5,"webMm":2,"thicknessMm":3}}
```

The calculated CAD bore is **8.42 mm**. The expected clearance range is 0.20–0.40 mm. Hole three in the strip tests the calculated size. Check the returned `samples` from left to right along +X. Print in the intended material and orientation, measure after cooling, and update the biases with those readings. Recalculate if you change material, print orientation or slicer settings.

`print_hole_gauge`, `print_bridge_coupon` and `print_thin_wall_coupon` return a reusable `recipe`, the overall XYZ dimensions in `sizeMm` and an editable CAD `design`. The bed is XZ and Y points up. Pass the design to [cad_build](cad-tools.md) for precision STEP. To get a mesh, use `cad_import` on the resulting STEP bytes in the same connection, review the returned scene, then `load` and `export` it. Geometry generation and history checks run locally. Building and importing STEP require the [Open CASCADE backend](cad.md).

For slicers that expect Z up, export 3MF directly. Feta's STL export retains native axes. To prepare an STL copy for these gauges, run the following with the imported Y-up scene active. Pass the returned `scene` to `load` and export STL. Use the original scene for 3MF.

```jsonl
{"op":"scene_rotate","args":{"direction":[1,0,0],"degrees":90,"pivot":[0,0,0]}}
```

## Inputs and assumptions

Fetch any complete call with `discover_tools` and a `name`. Its arguments are in `tool.inputSchema.examples[0]`. Dimensions use mm, volumes mm³, mass g, density g/cm³, time seconds unless stated, and temperatures °C. Percentages use 0–100, and flow multipliers use 1 for 100%. Costs use one currency throughout.

### Calibration and stock

| Operation | What it estimates |
| --- | --- |
| `print_flow_limit` | Speed at a measured volumetric flow limit, plus headroom at the requested speed. |
| `print_extrusion_length` | Feed length, volume and mass from a deposited path. Filament size is diameter. |
| `print_spool_remaining` | Length from gross minus tare mass. The reserve stays out of the full-job count. Unused mass includes the reserve. |
| `print_extruder_steps` | Steps/mm scaled by commanded travel divided by measured travel. The rotation-distance scale is the reciprocal. Check for slip before changing settings. |
| `print_flow_calibration` | Wall mean and sample standard deviation. The suggested multiplier assumes thickness scales linearly with flow. |
| `print_axis_calibration` | Least squares over paired nominal and measured lengths. Uses the inverse fit to size one target and flags extrapolation. |
| `print_shrink_compensation` | CAD size along each axis equals target divided by one minus fractional shrink. Negative percentages model expansion. |
| `print_fit_allowance` | Worst-case diameter stack with signed print biases and symmetric tolerances. Positive bias means oversize. |

### Deposition and travel

A flattened line of height *h* and width *w* has a rectangular core and two semicircular ends. Its cross-sectional area is *h* × (*w* − *h*) + π*h*²/4. Here *w* must be at least *h*.

| Operation | What it estimates |
| --- | --- |
| `print_wall_paths` | Whole path count and adjusted width. Each interior pitch equals deposited area divided by height. Verify the width against the nozzle. |
| `print_layer_schedule` | Keeps the first layer fixed and sizes the remaining equal layers to hit the requested height within regular layer limits. |
| `print_stair_step` | Normal cusp bound of layer height times the cosine of the surface angle from horizontal. |
| `print_overhang` | Projected support under the next bead. Angle is from vertical. Cooling and strand stiffness can change the outcome. |
| `print_bridge_layout` | Centres round strands at equal pitches across the width with anchoring at each end of the span. Excludes sag and travel. |
| `print_infill_spacing` | Parallel-line spacing for a target volume fraction, ignoring perimeter overlap and turns. |
| `print_brim` | Total centreline length of rectangular offset loops with rounded corners and a uniform initial gap. Pitch equals extrusion width. |
| `print_acceleration_time` | Triangular or trapezoidal move from rest to rest, with constant acceleration and no jerk limit. |

### Planning and test geometry

| Operation | What it estimates or generates |
| --- | --- |
| `print_bed_layout` | Chooses the larger rectangular grid of two uniform rotations. Returns centres for up to 1,024 requested copies measured from the lower bed corner. Check clips and keep-outs separately. |
| `print_purge` | Incoming mass for two transition directions. Supply measured flush volumes. Excludes towers and prime lines. |
| `print_resin_pixel` | Pixel pitch in microns and a nominal feature size in mm. Optical blur and overcure are outside this model. |
| `print_resin_cure` | Jacobs depth *Dₚ* ln(dose / critical dose), clipped at zero. Inputs use mJ/cm², mW/cm² and seconds. Fit a resin-specific curve first. |
| `print_resin_cycle` | Exposure, rest and one full lift/retract per layer, including base layers. Excludes controller overhead. |
| `print_batch_cost` | Expected attempts = accepted parts / fractional yield. Each attempt incurs full time, material and energy costs. Setup is charged once. |
| `print_temperature_tower` | One-based slicer layers and Z ranges for uniform-height bands. Verify all temperatures against material and printer limits. |
| `print_hole_gauge` | Through-hole strip with increasing diameters and fixed minimum web. |
| `print_bridge_coupon` | Two piers with a single unsupported flat deck. |
| `print_thin_wall_coupon` | Progressively thicker ribs with a fixed gap on a common base. |
