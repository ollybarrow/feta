# Automatic mechanical understanding

Give Feta a static GLB, a scene, or a semantic snapshot. It infers an assembly from the geometry, writes a motion plan and tests a six-second demonstration. You can inspect the evidence and change every joint before exporting another clip. The Rust implementation runs locally without a model provider or Blender.

## Try the examples

Run from the repository root with a release build. Use a fresh destination each time.

```sh
mkdir -p out
feta=target/release/feta
"$feta" understand examples/mechanics/gears.json -o out/gears
"$feta" understand examples/mechanics/belt.json -o out/belt
"$feta" understand benchmarks/meridian-650/scene.json -o out/bike
```

Open a generated `model.glb` in an animation player with meshopt support. The small gear pair turns in opposite directions. On the belt drive, the same two tooth counts give the same speed ratio with both shafts turning in the same direction. The belt itself stays still.

## Inspect first

```sh
"$feta" understand out/gears/source.glb --analysis-only -o out/scan
"$feta" animate out/scan/source.glb out/scan/proposal.json -o out/replay
cmp out/gears/model.glb out/replay/model.glb
```

| File | What to inspect |
| --- | --- |
| `source.glb` | The imported static scene. This is the exact input for replay, including any split islands. Keep the original model separately. |
| `assembly.json` | Recognition status, features, evidence, confidence, stationary nodes, warnings and assumptions. |
| `proposal.json` | Initial editable [motion plan](motion.md) when a supported mechanism was found. Check part assignments, pivots, parent joints and tests. |
| `report.json` | Sampled results for each attempt, including failures. |
| `motion.json`, `model.glb` | The accepted plan and resulting GLB. Both require a passing attempt. |

With no supported mechanism, the CLI returns `recognized: false` and leaves the source static. Analysis alone stops before motion checks. By default a vehicle plan can retry with smaller demonstration travel while keeping the same tests. A failed last attempt returns an error and leaves the report for review. Inspect that report before changing a parameter or correcting an assignment.

A GLB plan addresses the flattened scene with `part:` selectors. Names are only handles. The detector uses world-space triangle positions and topology. You can change motion parameters with `--set` or edit a copy of the plan. Use native JSON for changes to geometry or dimensions. The [agent interfaces](agent-interfaces.md) also expose `understand`.

## What the geometry can tell you

- **Wheel sets** need compatible circular bodies and a plausible shared support plane. Feta groups coaxial rings, radial spokes, tread and some details in contact with the wheel. It proposes a hinge about each axle.
- **Two-wheel suspension** uses a Y-up frame. Paired guide tubes beside one axle suggest steering. A separate lower guide can support sliding travel. Paired rails meeting a transverse pin suggest a swingarm. Struts between compact mounts can follow the moving arm. Ambiguous front ends get a warning.
- **Drives** use repeated tooth profiles, pitch, axle separation and alignment. A meshing pair gets a negative ratio. A connecting loop around separated sprockets gives a positive ratio. The demonstration selects the driver. Shared gears in longer trains can leave some pairs unanimated.

Treat confidence as a heuristic. Repeated discs may be decorative. Geometry cannot uniquely identify fixed hardware, internal constraints, physical travel limits or driver direction. Review small fasteners, controls and flexible cables at both extremes. Steering angle, speed and suspension stroke in a proposal are demonstration settings. The solver checks selected pairs at sample times. It does not simulate loads, ground contact or belt flex.

## Input and limits

Use a self-contained, unrigged glTF 2.0 binary, including Feta Standard or Packed. Feta reads the active scene, flattens nested transforms and assigns unique handles to mesh instances. The original material bindings and vertex streams stay in the file. Animated, skinned, externally referenced and unsupported geometry can be rejected. CLI imports are limited to 256 MiB and analysis to 4,096 parts.

Separate moving bodies make the strongest inputs. By default Feta can split disconnected hardware batches that span wheel assemblies. For a model exported as one mesh, try `--split` to separate every vertex-connected island first. This option expects one triangle-list primitive per mesh. It can increase draw calls and separate decoration from its owner. It cannot cut motion boundaries through welded surfaces. Compare the resulting groups with the original model.
