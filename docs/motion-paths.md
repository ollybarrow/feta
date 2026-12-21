# Route a moving assembly around obstacles

Give Feta a payload, a destination and a minimum gap. It finds a route for a rigid assembly, builds synchronized joint tracks and checks the animated mesh. By default the assembly only slides. Allow [turns](motion-turns.md) to get through a narrow opening. Start with a native scene, a semantic snapshot or a static GLB. The same planner is available to agents as `plan_motion_path`.

If the payload rides on a chain of hinges and sliders, use [joint path planning](joint-paths.md) to move the links together within their limits.

When the obstacle can move, [reserve its entire travel](motion-envelope.md) and route around the resulting boxes.

For several assemblies that follow fixed paths and need to take turns, use [motion coordination](motion-coordination.md).

![The Flux carrier following a dashed trajectory around two staggered guards in the offline motion editor](images/gallery/flux-route.png)

## Transfer a carrier through a workcell

The [Flux S2 workcell](../examples/motion/transfer.json) has an orange carrier and two teal guards. Sending the carrier straight to the other pad hits the north guard. In the example, the resulting route travels 1.023 m. The closest sampled gap is about 8.003 mm. The [request](../examples/motion/transfer-route.json) asks Feta to move all 11 carrier parts together, without lifting the carrier or coming within 8 mm of the fixed geometry.

```json
{
  "parts": ["Pod *"],
  "waypoints": [[0.732, 0, 0]],
  "bounds": [[0, 0, -0.15], [0.732, 0, 0.15]],
  "clearance": 0.008,
  "duration": 2.75,
  "fps": 12
}
```

From the repository root, build the CLI and choose new output paths.

```sh
cargo build --release --locked
export PATH="$PWD/target/release:$PATH"
mkdir -p out
feta route-motion examples/motion/transfer.json examples/motion/transfer-route.json \
  --editor -o out/transfer
```

Open `out/transfer/editor.html` in a WebGL 2 browser and press **Play**. Orbit toward an overhead view to see the detour. The dashed guide traces the centre of the selected part's bounding box. Switch between **Move Z** and **Move X** to inspect the two components of the same path. The diamond markers show key times. **Guides** hides the overlays.

For a deliberate failure, set both Z bounds to zero in a copy of the request. The straight lane is blocked, so Feta reports the conflicting parts and skips the animation.

For a three-axis move, substitute [transfer-lift.json](../examples/motion/transfer-lift.json) and a new output directory. This request unlocks Y travel and adds a waypoint 155 mm above the carrier's starting height. The carrier passes through it on the way to the other pad. An offset of `[0,0,0]` at the end brings the assembly home.

## Inspect and film the result

| Output | What to check |
| --- | --- |
| `route.json` | The moving and stationary selections, requested gap, largest per-pair numerical margin (`maxGuard`), path length in metres and each offset with its time. `direct` means every requested leg needed no detour. `blockedLegs` lists a blocking pair per affected leg. `waypointIndices` locates the required destinations in the path, counting from zero. |
| `report.json` | Native motion checks. Inspect the sample count, pair count, closest surfaces and witness points. A null nearest result means the gap exceeded the probe radius at every sample. |
| `motion.json` | An editable [motion plan](motion.md) with one linear slider per used axis. A turn adds a hinge. The innermost joint owns all moving parts. |
| `model.glb` | The accepted animated clip. Native sources use Packed geometry. Imported models retain the input profile. |
| `editor.html` | Optional [offline motion editor](motion-editor.md) with embedded geometry. Keep the original source and check the contents before sharing. |

Use the [three-shot storyboard](../examples/motion/transfer-film.json) for a frame proof and an MP4. The final frames hold the docked pose. Only the movie needs FFmpeg.

```sh
feta video out/transfer/model.glb --play --storyboard examples/motion/transfer-film.json \
  --frame 16 -o out/crossing.png
feta video out/transfer/model.glb --play --storyboard examples/motion/transfer-film.json \
  -o out/transfer.mp4
```

To change speed in the editor, set **Seconds** to 4 and use **Export motion**. Save the download as `out/slow.json` and run `feta animate examples/motion/transfer.json out/slow.json -o out/slow`. Editing keys or easing can change the path. The original swept-box result covers only the generated plan. Native replay repeats the sampled triangle checks. To plan a new path with continuous box checks, edit the request and run `route-motion` again.

## Plan another move

```text
feta route-motion SOURCE.json|MODEL.glb REQUEST.json [--editor] -o NEW_DIR
```

- `parts` selects the payload. Use literal names, `part:name` or `prefix*`. Snapshots also support `@group` and `role:roleName`. Use separate named meshes for moving pieces and fixed obstacles.
- Omit `obstacles` to avoid every other part. An explicit nonempty list limits the checks to those stationary parts. Excluded parts can be crossed. Account for intentional contact, such as a guide rail, before choosing the selection.
- `waypoints` contains 1–16 ordered XYZ translations **from rest**, in metres, with Y up. The initial offset is zero. Adjacent poses must differ. Feta preserves each waypoint and divides the duration in proportion to translation and rotational arc length. Corners change direction immediately.
- Optional [`turn`](motion-turns.md) specifies the pivot, axis and extra angles at which translation is allowed. Feta checks complete turns between angles. Set `turn.atWaypoints` to require an orientation at each destination.
- Optional `bounds` limits the translation of the entire group. Both the origin and every requested offset must lie within these limits. The generated sliders retain explicit travel limits. Set the minimum and maximum to zero on any axis to lock it. Coordinates are limited to ±10⁹ m.
- `clearance` is a required nonnegative distance in metres. Contact blocks a route even at zero. `duration` defaults to 3 seconds (0.001–120) and `fps` to 24 (1–120).

## Agent workflow

Load the model in a live [MCP or JSON Lines session](agent-interfaces.md). Call `plan_motion_path` with the request above under `request`, optional semantic `groups` and the current `ifRevision`. The operation is read-only. It returns `route` and `motion`. Pass the returned `motion` as `plan` to `simulate_motion` with the same revision. Inspect `report.pass` and call `animate` for the accepted GLB. Replan after a change to geometry or membership.

## What the checks cover

Feta expands each fixed box by the reflected moving box and the requested clearance on all axes. The planner intersects **whole segments** with these forbidden offsets, including between video frames. Native bounds include both the input and decoded Packed geometry. A small additional margin accounts for floating-point precision. Each part keeps its own box so space between separate payload pieces can remain usable.

When a direct move is blocked, A* searches along axes just outside the faces of encountered obstacles. Feta tries the farthest visible shortcut first and tests the result against every selected pair. It replans when a new blocker appears. This is a bounded search for a feasible sequence of slides and optional turns. A hollow part, diagonal gap or tight channel may be blocked by its enclosing box. A search failure does not prove the real assembly is trapped.

Use up to 1,024 selectors per selection and 32,768 moving–fixed part pairs. The search stops at 128 encountered blocking boxes per leg, 100,000 expanded nodes or 12 million box probes. Native checks allow 10 million pair samples. Narrow the selection or supply intermediate offsets for difficult moves. The native check measures triangle surface gaps at frame times and authored keys. Neither check models force, acceleration, flexible bodies or moving obstacles.

The translation construction follows the [CGAL 3D Minkowski sum example](https://github.com/CGAL/cgal/blob/v6.2.1/Minkowski_sum_3/doc/Minkowski_sum_3/Minkowski_sum_3.txt#L16-L30) from [6.2.1, 4 September 2026](https://github.com/CGAL/cgal/releases/tag/v6.2.1). The shortcut order follows [OMPL PathSimplifier](https://github.com/ompl/ompl/blob/2.0.3/src/ompl/geometric/src/PathSimplifier.cpp#L225-L253) from [2.0.3, 9 December 2026](https://github.com/ompl/ompl/releases/tag/2.0.3). Feta implements both steps locally in Rust.
