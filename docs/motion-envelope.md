# Reserve space for moving parts

A robot carries a crate from one stand to another. Where can a second tool travel without entering the gripper's path? Export the space occupied during the entire move, inspect it in 3D and use the resulting boxes as obstacles in a new layout.

![Reach 04 carrying a crate halfway through a turn, with the gripper and cargo envelope in amber](images/gallery/reach-envelope.png)

## Try Reach 04

From the repository root after a release build, choose fresh output paths. The first command after setup checks the [arm](../examples/motion/reach.json) and its [four-second motion](../examples/motion/reach-motion.json). The second reserves space for the 14 gripper and cargo parts, including a 5 mm margin.

```sh
F=target/release/feta
mkdir -p out
$F animate examples/motion/reach.json examples/motion/reach-motion.json -o out/arm
$F motion-envelope examples/motion/reach.json examples/motion/reach-motion.json \
  --cell 0.02 --margin 0.005 --part 'Tool *' -o out/reach
```

Open `out/reach/review.html` offline in a browser with WebGL 2. Play or scrub to 2 seconds. The wrist keeps the crate level as the arm lifts, extends and turns. Switch from **Overlay** to **Envelope**, choose **Top** and lower **Envelope cut · Y** to inspect the lower layers. Drag to orbit, Shift-drag to pan and scroll to zoom. **Show full height** restores the whole volume.

The amber overlay shows the entire reservation, including regions behind other geometry. The cut and playhead only affect the view. On a 20 mm grid this example reserves **105.928 L** in 13,241 cells merged into 376 boxes. To include the rest of the moving arm, omit `--part` and try `--cell 0.03`.

## Route a second tool

Run the [agent example](../examples/agents/envelope.py) with Python 3. It starts its own Feta session and requests the same envelope. It then loads a **separate layout** containing only those boxes and a 60 mm cube called Probe.

```sh
python3 -B examples/agents/envelope.py "$F" -o out/probe
$F animate out/probe/scene.json out/probe/motion.json -o out/probe/clip
$F review-motion out/probe/scene.json out/probe/direct.json \
  --compare out/probe/motion.json --substeps 16 -o out/probe/comparison
```

The straight 580 mm crossing enters the reservation. The [path planner](motion-paths.md) finds a 660 mm route that drops about 120 mm, crosses beneath the gripper and rises again. Check `out/probe/route.json` for the blocked leg and detour. The closest sampled gap in `out/probe/clip/report.json` is about 10.003 mm against a requested 10 mm **from the boxes**.

Open `out/probe/comparison/review.html`. **Original** shows the straight crossing with contact at `Keep-out 208`. Choose **Alternative**, then **Closest** to locate the smallest gap. The viewer rounds it to 10 mm. The report records the distance in metres across 609 samples per path, including points between baked poses.

The example excludes the arm, stands and base from this second layout. Include all relevant obstacles when planning a real workcell. Use [motion coordination](motion-coordination.md) if two tools should occupy the same space at different times.

## Inputs and files

```sh
feta motion-envelope SOURCE.json|MODEL.glb PLAN.json --cell METRES [--margin METRES] [--part SELECTOR]... -o NEW_DIR
```

Use a native scene, semantic snapshot or static GLB and a literal [motion plan](motion.md#define-a-joint) with hinges, sliders, parents and optional drives. Resolve expressions, geometry changes and repairs first. Link joints are unsupported. Joint limits apply. Run `animate` or `simulate_motion` separately for plan checks.

- `--cell` is the positive edge length of a grid cube in metres. The grid starts at the world origin, with Y up. `--margin` adds a nonnegative distance in metres and defaults to zero.
- By default all parts assigned to joints contribute, even if held still. Repeat `--part` to combine names or selectors such as `'Tool *'`. Each selected part must belong to a joint. Native snapshots also support groups and roles.
- `scene.json` contains editable boxes named `Keep-out 001` and up in the original coordinate system. `model.glb` contains the same reservation in static Standard glTF. Neither includes the source assembly.
- `motion.json` expands the joint selectors for replay against the **original** model. `review.html` embeds both the assembly and the reservation.
- `report.json` lists the selection, grid, occupied cell and box counts, outer bounds in metres and union volume in cubic metres. `samples` counts baked poses. `partIntervals` counts the swept subintervals across all selected parts. `maxChordError` and `maxGuard` give the largest allowances for curved travel and numeric precision in metres.

In a live session call `motion_envelope` with `plan`, `cell`, optional `margin`, `parts`, `groups` and `ifRevision`. Read `scene` and `report` from the result. The operation leaves the current assembly and revision unchanged. Keep the original session or snapshot when loading the reservation elsewhere.

## How to interpret the volume

A [swept volume](https://www.dgp.toronto.edu/projects/swept-volumes/#abstract) combines the space occupied at every instant. Feta approximates it conservatively using each part's rest bounding box. For native inputs the bounds include both original and Packed vertices. The sweep follows the baked [glTF interpolation](https://github.com/KhronosGroup/glTF/blob/5fee79829eb718a9a62c5913de82ef0b02f81f05/specification/2.0/Specification.adoc#L3407-L3441) between poses.

Feta [bounds the deviation from a straight chord](https://github.com/ipc-sim/ipc-toolkit/blob/v1.6.2/docs/source/tutorials/nonlinear_ccd.rst#L1-L6) through the joint chain. It subdivides until the allowance is at most one eighth of a cell. It tests [box projections](https://github.com/coal-library/coal/blob/v3.0.4/src/BV/OBB.cpp#L161-L284) expanded by this allowance, the margin and a numeric guard. Overlapping cells count once.

Curved surfaces, holes, oblique travel and cells touching a boundary can all reserve extra space. Finer grids reduce stair steps but retain the part bounds. This is a layout estimate. It cannot certify collision freedom or machine safety. For distances and witnesses use [clearance review](motion-review.md).

Keep coordinates within one million cells of the origin. The sweep allows 250,000 part intervals, two million joint steps, two million candidate grid rows and 512 output boxes. Leave space under the 512-part session limit for anything you add. If a budget is exceeded, choose a coarser grid or a smaller selection.
