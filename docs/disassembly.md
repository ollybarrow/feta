# Intelligent disassembly and exploded views

Feta finds an order for removing individual solids, checks straight movement against the remaining geometry, then separates the parts in an exploded layout. It also exports a reversible sequence for inspection. The source stays assembled.

![The exploded Cove driver in the offline viewer, with a timeline and an ordered list of removable parts](images/disassembly.png)

## Try the speaker driver

Use the nine-part [Cove example](../examples/disassembly/scene.json) from the repository root. The model is ready to use. Rebuilding the mesh with the optional [generator](../examples/disassembly/generate.py) requires Python and SciPy.

```sh
feta disassemble examples/disassembly/scene.json
feta disassemble examples/disassembly/scene.json --plan examples/disassembly/rules.json -o cove
```

The first command prints the automatic order. The second applies [service constraints](../examples/disassembly/rules.json), including the required screw and lid order, and saves a review bundle. Use a new directory with an existing parent. `feta explode` and `feta assembly disassemble` accept the same arguments. Flags `--anchor PART`, `--direction +y` and `--gap-mm 12` override the corresponding plan options.

Open **`cove/viewer.html`** in a WebGL browser. It contains all the geometry and runs offline. Pick a part or its row to highlight it. Drag or use the arrow keys to orbit, Shift-drag to pan, and scroll or pinch to zoom. Play the removal steps, drag the timeline to a position, or reverse the sequence to see reassembly. Travel guides show the motion relative to the fixed base. A text list remains available if WebGL is disabled.

| File | Purpose |
| --- | --- |
| `source.json`, `rules.json` | Replay with the same geometry and effective input rules. |
| `report.json`, `instructions.md` | Inspect the order, world directions, offsets, limitations and diagnostics. |
| `exploded.json`, `exploded.glb`, `preview.png` | Edit, export and inspect the separated pose. |
| `motion.json`, `animated.glb` | Replay the generated [slider joints](motion.md) or view the standard glTF animation. |
| `viewer.html` | Interactive model, timeline, selection and travel guides. |

Freeze a frame one second into the clip or render the final exploded model with a transparent background.

```sh
feta pose cove/animated.glb --time 1 -o two-screws.glb
feta render cove/exploded.glb --studio --transparent --4k -o cove-4k.png
```

## Switch between the three workspaces

Open `cove/viewer.html` and use the top-right controls. Each view remembers its camera and pauses its motion when you switch. Applied colours carry across the views. Save the scene before closing the file. Switching views closes the editor and drops any unapplied preview.

| Workspace | Try it | Open directly |
| --- | --- | --- |
| **Build station** | Hover over a part to see its name and XYZ dimensions in millimetres. Tap it to edit. **Explode** separates the parts. Dimensions always describe the original geometry. | `#build` |
| **Simulate** | Play, pause or orbit the live 3D window beside a still of the assembled model. Use the corner arrows to expand it, or press **Simulate** again to toggle its size. | `#simulate` |
| **Build it** | Choose a step by name. Follow the blue arrow and press **Fit part**. Pause, replay or move to the next step. Future pieces stay hidden until needed. **Start over** returns to step one. | `#build-it` |

Choose **Measure** to [mark two points](viewer-measure.md) on the assembled model. Choose [Move B](placement.md) to position the second part using XYZ offsets. You can also save surface checks or attach the span to a change request.

Use **Parts** to reach a small or hidden component without moving the camera. On a phone, tap **Parts** to open the list. Models with five or more parts have a search field. Try typing `screw` in Cove, choose **Screw-1**, then tap an orange swatch. **Apply** carries the colour into the simulation and the step preview in **Build it**. **Undo** restores the previous colour.

The **X**, **Y** and **Z** buttons align the camera to the right, top and front views. **Fit model** centres the view at the current angle. **Reset view** also restores the original angle.

Append the fragment to the viewer address before opening it. Narrow screens may show just the cube, play and book icons. A static `feta visualize` file opens in Build station by default, Surface checks with [`--checks`](surface-checks.md), or [Compare](#compare-two-revisions) with `--compare`. Use `#build` to start that file in Build station. Use [the speaker command](#try-the-speaker-driver) to generate a motion plan. **Simulate** plays the planned removal and reassembly, or the [wall mount action](#review-a-wall-mount-in-use) when the rules specify one.

**Build it** needs a complete plan. It reverses both the removal order and each movement direction, keeping the anchor fixed. Cove starts by lowering the diaphragm 29 mm along −Y onto the base and ends with the three screws. Ridge fits the board onto its existing brackets in one step. The travel distances describe the exploded layout. Check real insertion depth, tool access, threads, torque and load limits separately.

Run the [workspace browser tests](../tests/disassembly/stations_browser.py) with `python3 -B tests/disassembly/stations_browser.py target/debug/feta` and the Playwright setup below.

## Compare two revisions

Use two scenes or snapshots in the same world frame. For a ready-made example, [generate the Caldera intake](surface-checks.md#try-the-caldera-intake) and run this in the output directory.

```sh
"$feta" visualize scene.json --compare seed.json --checks checks.json -o review.html
```

![Caldera in Compare with a shared camera. The isolated vane has a peak error of 2.971 mm before and 0.07065 mm after.](images/caldera-compare.png)

Open **review.html** offline. The left side shows the earlier model and the right shows the current one. Try **Duct vane 1 R**, then **Isolate**. Drag the round handle across the vane, or focus it and use the arrow keys. **Home** shows the current revision and **End** shows the earlier one. The buttons below the model also switch between full and split views. Orbit and zoom affect both sides. Camera fit includes both versions of the visible parts.

- Click a visible part on either side. The arrows step through changes. The part menu also includes unchanged parts and **Whole assembly**. A new or removed part is absent on one side.
- Without `--checks`, selected parts show world-axis bounding box sizes in mm. With [a shared plan](surface-checks.md), both models must contain every checked name. The overview counts passing parts. A checked part shows the larger native or Packed peak error on each side. Open **Surface checks** for the current revision's worst point.
- Switch to **Build station** to edit a part that exists in the current model. **Save scene** includes only that model. Compare always shows the original inputs. Generate a new review after saving edits. Append `#build` or `#checks` to start in another available view.

The CLI reports `comparison.added`, `removed`, `changed`, `geometry` and `appearance` by exact part name, the `unchanged` count and whether common parts were `reordered`. Renaming counts as removal and addition. Feta compares normalized part definitions exactly. Rounding or a different construction can flag equivalent shapes. The viewer shows flat colours and lists material changes. Each scene has the usual 120-part and 400,000-triangle limits. Both meshes are embedded, so share the HTML only with people who may see both designs.

With checks, read `comparison.beforeVerification` and `verification` for the earlier and current results. They measure fresh exports. Verify the actual file separately when handing off a GLB.

Run the [comparison browser test](../tests/disassembly/comparison_browser.py) with `python3 -B tests/disassembly/comparison_browser.py target/debug/feta` and the Playwright setup below.

## Present and edit a model

For an editable scene or snapshot, open the following output locally in a browser with WebGL.

```sh
feta visualize examples/disassembly/scene.json -o speaker.html
```

This static view accepts 1–120 named parts and at most 400,000 triangles. It works with open panels such as the [Caldera fascia](../examples/agents/fascia.py). It makes no motion or clearance claims. The HTML contains the model's geometry and editable scene. Treat it as you would the source file.

![The Caldera intake vane selected in blue, with a local orange preview in the change bubble](images/caldera-colour.png)

1. Drag to orbit, Shift-drag to pan and scroll or pinch to zoom. The arrow and plus/minus keys work with the canvas focused. **Rotate** starts a continuous orbit. **Reset view** restores the camera and keeps the selected part.
2. Tap a visible screw or use **Change** and the part selector. The white leader follows the picked point during camera movement. Only visible edges get a blue outline.
3. Pick a swatch or type `make this black`, `orange` or a six-digit hex colour such as `#DA632C`. **Preview** changes the display. **Apply** keeps the colour for this session. **Undo** restores the previous colour. Closing or switching parts cancels an unapplied preview.
4. **Save scene** downloads the assembled scene with applied colours, in metres. Rebuild with `feta build scene.json -o revised.glb`. Keep the original project for semantic groups, recipes, history and disassembly rules. The viewer saves scene data only. Its flat shading approximates the colours of the final materials.

For a request like “shorten this screw by 2 mm”, choose **Save request**. Give the agent both JSON downloads. The request contains the scene name, selected part, instruction, other part names in `lockParts`, and an approximate rest-space point in metres. Check `pointSource` for a depth-buffer pick, a bounds centre or a [measured surface](surface-checks.md). Use actual geometry for dimensions. The page never sends or executes the instruction. Confirm the matching model, apply [guarded edits](guarded-edits.md) and repeat the relevant checks.

### Hang a snowboard

Generate an original 1,560 mm board and two fixed supports with Python 3.

```sh
python3 -B examples/disassembly/board.py ridge
feta disassemble ridge/scene.json --plan ridge/rules.json -o rack
```

Open `rack/viewer.html`, choose **Present** and press **Fit board** to seat the board. **Remove board** lifts it 283.74 mm. You can also open a review with the fragment `#present`. The dock restarts or plays the sequence. Tap a part to edit its colour or run **Fit** or **Remove**. Feta traverses intermediate steps in order, including any prerequisites. The board and bindings travel together. The straight path checks clearance, leaving human handling, gravity, retention strength and fastener loads untested.

Press Escape to close the editor, then Escape again to return to the detailed view. On touchscreens choose **Change** then **Details**. The detailed viewer opens by default unless the rules request a wall mount.

The interaction draws on [Claude 3D Builds](https://claude.com/resources/articles/claude-3d-builds) (21 December 2026), [model-viewer surface annotations](https://modelviewer.dev/examples/annotations/) and [Three.js GPU picking](https://github.com/mrdoob/three.js/blob/r188/examples/webgl_interactive_cubes_gpu.html). Feta uses its own WebGL pass to pick a visible fragment and recover a point that follows the moving part. To repeat the [browser checks](../tests/disassembly/browser.py), install Python Playwright and Chromium, then run `python3 -B tests/disassembly/browser.py target/debug/feta`. Set `CHROMIUM` to use a system browser.

### Review a wall mount in use

Start with the Ridge scene above or generate a second assembly with two independent brackets.

```sh
feta disassemble ridge/scene.json --plan ridge/mount.json -o ridge-room
python3 -B examples/disassembly/shelf.py linde
feta disassemble linde/scene.json --plan linde/mount.json -o linde-room
```

Open either output's `viewer.html` offline. Hover **Hang the board** to trace the visible edges. Click it to watch the handler crouch, lift and seat the board. After the hands release, the camera moves in. Use the dock's middle button to pause, resume or reverse. **Restart** returns to the floor. The cabinet follows its own route without the snowboard handler.

![Ridge floor, lift and mounted poses in the offline viewer](images/ridge-mount.jpg)

- Drag the seated part up a little and release it to test its return to the brackets. In both examples you can also pull it free. With reduced motion, the prompt switches to **Lower** and the transfer jumps between endpoints.
- Drag the room to orbit, Shift-drag to pan or pinch to zoom. Tap a part to preview a colour or save a request. **Reset view** restores framing without changing the pose.
- Press Escape or choose **Change → Details** for the usual inspector. **Mount** reopens the room. Use `#details` or `#present` to open a bundle directly in either earlier mode. Without a mount rule, the inspector still opens first.

For your own model, use the assembled pose with Y up and the wall behind the parts along negative Z. For example, a two-part rack can use these rules.

```json
{"anchor":"supports","directions":{"panel":["+y"]},"mount":{"part":"panel","heightMm":1350}}
```

Agents can search `discover_tools` for `wall mount` and pass the same rules to `plan_disassembly` or `exploded_view`. Require a complete plan with the named part first along +Y. Use `before` to resolve competing removals. Check `pass` first. Blocked plans keep their diagnostics and omit the room.

The report's `mount.offsetsM` are rest-relative translations at `timesS`. The first pose is held through 1.35 s. The part rises in front of all fixed bounds, moves back above them and follows the checked extraction ray in reverse to seat at 5.45 s. `clearanceMm` measures separation along Z during lift and Y during approach. For Ridge both gaps are 156 mm. For Linde both are 125 mm. These gaps exclude the final seating contact.

The articulated grip and paint pattern are calibrated for Ridge only. The room, lighting, person, livery and mounting motion stay out of the editable scene and GLBs. Only the payload moves in the review. By default a tug stays in the vertical extraction lane and gravity returns the part to its seat.

For the [browser regression](../tests/disassembly/mount_browser.py), use the same Playwright setup as above and run `python3 -B tests/disassembly/mount_browser.py target/debug/feta`. The hand targets follow the object's trajectory, an approach also explored in [OMOMO](https://lijiaman.github.io/projects/omomo/) (SIGGRAPH Asia 2023). Feta solves the limbs analytically. The WebGL shadow pass uses projected depth and filtered coverage, related to the [Three.js r188 contact shadow example](https://github.com/mrdoob/three.js/blob/r188/examples/webgl_shadow_contact.html).

### Measure live playback

On software WebGL drivers such as SwiftShader and llvmpipe, the viewer draws moving wall mounts on the CPU for assemblies up to 40,000 triangles. It projects the original part triangles with the same camera and depth tests, using a smaller image (about 120,000 pixels), a coarser figure, cached room textures and simplified lighting. Pause or stop moving the camera to restore the detailed WebGL view. Picking always uses WebGL. Hardware acceleration, unknown drivers and larger assemblies keep the WebGL renderer during motion too.

Run the [playback benchmark](../tests/disassembly/playback_browser.py) with the Playwright setup above. Use Ridge with the drop enabled. Compare two generated HTML files on the same idle machine and browser, with the same viewport and driver.

```sh
python3 -B tests/disassembly/playback_browser.py ridge-room/viewer.html
node --test tests/disassembly/motion.mjs
```

The script reports the real-time lift, orbit and fall separately. It counts viewer draws from each trigger, including the first draw delay. Median and 95th percentile intervals between successive draws are in milliseconds. These timings depend on the device and system load. They do not measure display scanout or the frame rate of a rendered movie. The [geometry checks](../tests/disassembly/motion.mjs) cover depth, occlusion, shadow receivers and the handler's grip.

### Pull a part off its supports

Generate either example above, hang the part, then click **Tug** or drag it up until **Release to drop** appears. Release it there to clear the supports and tip it forward. Drag back down before releasing to cancel the drop. The middle dock button pauses and resumes the fall. After landing, tap a surface and save a change request. The picked point is in the original assembled coordinates. **Reset the board** puts it back on the brackets and keeps your camera controls. **Restart** returns to the opening scene.

![The board clearing the supports, tipping forward and resting on the floor](images/ridge-release.jpg)

For your own model, add `"drop":true` inside `mount`. This is optional in the rules file and both MCP tools. The returned `mount.drop` object describes the same trajectory the viewer uses.

| Field | How to read it |
| --- | --- |
| `outM`, `radiusM` | After lifting by `mount.offsetsM[1][1]`, the part moves along +Z to this rest-relative offset. The turn radius encloses the mesh around its bounding box centre along X. |
| `clearanceMm` | Minimum guaranteed forward gap between the entire turning cylinder and all fixed parts. The planner extends the withdrawal if needed. This gap is distinct from the approach and lift gaps. |
| `impactS` | Time from the end of withdrawal to first floor contact. The automatic tug adds 0.39 s for the lift and 0.30 s for withdrawal. Manual release adds just the withdrawal. |
| `spinRadS`, `gravityMps2` | The launch supplies positive X spin, capped at 4.5 rad/s and 1 m/s at the outer radius. Vertical speed starts at zero. Centre height drops by ½gt² until impact. |
| `profileYZ`, `landingKeys` | Extreme mesh points in local metres, then contact poses as [time since launch in seconds, centre height above the floor in metres, angle in radians]. |

The solver checks the lowest point of the rotated profile, including bindings and trim. After first contact it applies normal impulses and angular damping at 720 Hz, sampling at 60 Hz until quiet or two seconds after impact. The viewer checks support again between samples. For Ridge, the swept cylinder clears the brackets by at least 77.37 mm and impact occurs 0.571 s after launch. For Linde the corresponding values are 80.73 mm and 0.471 s.

This is a guided release with a smooth floor, box inertia and an assumed initial spin. It cannot predict retention, fastener loads, breakage or collisions with the illustrative furnishings. Test the hardware separately. The projected convex profile must have 3–4,096 vertices.

The swept clearance check addresses the curved paths discussed in [Intersection-free Rigid Body Dynamics](https://ipc-sim.github.io/rigid-ipc/) (2021). The fixed simulation steps follow the principle in [Box2D’s simulation guide](https://box2d.org/documentation/md_simulation.html). Feta uses its own one-axis solver. Run [the browser checks](../tests/disassembly/release_browser.py) with `python3 -B tests/disassembly/release_browser.py target/debug/feta`.

## Specify service constraints

Use a Feta scene or snapshot containing 2–120 named, closed parts and up to 400,000 triangles. Each name moves as one rigid body, even if it contains several disconnected shells. For a source assembly, run [the mate solver](assembly.md) first and use its solved `scene.json`. For imported geometry, preserve separate parts during [import](reverse.md). The planner cannot infer separate rigid parts from a fused surface.

A rules file accepts these optional fields. Use exact names, including case.

| Field | Meaning |
| --- | --- |
| `anchor` | Fixed part. By default Feta favours a non-fastener named `base`, then a name containing the word base, then larger bounding volume. |
| `preferredDirection` | Prefer one of `+x`, `-x`, `+y`, `-y`, `+z` or `-z` when free. Y is up. |
| `directions` | Map a moving part name to a nonempty array of allowed directions. For example, `{"lid":["+y"]}` requires an upward lift. Other moving parts may use all six directions. |
| `before` | Ordering pairs such as `[["screw-1","lid"]]`. Every first part must be out before the second is eligible. Duplicate pairs, cycles and dependencies requiring the anchor to move are invalid. |
| `fasteners` | Prioritise the named parts when accessible. Omit for word-based recognition of screw, nut, bolt, washer, fastener, rivet and clip. An empty list disables detection. |
| `mount` | Optional [wall mount review](#review-a-wall-mount-in-use). Set `part` and `heightMm` (seated bounding box centre above the floor, positive up to 5,000 mm). The floor must clear the assembly and allow a lift. Reserve `ridge: true` for the 1,400 mm snowboard fixture. |
| `gapMm` | Display spacing in millimetres, from 0.01 to 100,000. Defaults to 15% of the largest span, clamped to that range. It has no effect on path clearance. |

## Use from an agent

Both tools are read-only and accept an explicit `scene` or the current session. The examples below run together in `feta serve` and work through [MCP](agent-interfaces.md) with the same arguments.

```jsonl
{"op":"load","args":{"scene":{"version":1,"name":"Housing","parts":[{"name":"base","shape":{"type":"box","center":[0,0.003,0],"size":[0.08,0.006,0.06]}},{"name":"spacer","shape":{"type":"box","center":[0,0.009,0],"size":[0.04,0.006,0.04]}},{"name":"lid","shape":{"type":"box","center":[0,0.014,0],"size":[0.08,0.004,0.06]}}]}}}
{"op":"plan_disassembly","args":{"anchor":"base","preferredDirection":"+y","gapMm":12,"ifRevision":1}}
{"op":"exploded_view","args":{"anchor":"base","preferredDirection":"+y","gapMm":12,"progress":0.5,"ifRevision":1}}
{"op":"exploded_view","args":{"anchor":"base","preferredDirection":"+y","gapMm":12,"ifRevision":1}}
{"op":"plan_disassembly","args":{"anchor":"base","directions":{"spacer":["+y"]},"before":[["spacer","lid"]],"ifRevision":1}}
```

The first plan moves the lid up by 24 mm and then the spacer by 12 mm. At `progress: 0.5` only the lid has moved. The last request illustrates a conflict. The lid obstructs the spacer and the ordering rule forbids moving the lid first. Inspect `blocked[].byDirection` for physical obstructions and `blocked[].waitingFor` for unresolved prerequisites. CLI failures use a nonzero exit and, when given a new destination, publish just the source, rules, report and instructions.

On success both tools return `steps` and `motion`. Each step has a signed direction, an offset vector in **metres** and a distance in **millimetres**. Each move takes half a second with smooth easing. Pass `motion` as the `plan` for `animate` with the original scene loaded. `exploded_view` additionally returns an editable `scene`. The progress fraction runs from 0 (assembled) to 1 (fully exploded, the default). Load the returned scene explicitly to adopt it. The simpler [scene_explode](modelling-tools.md) and manual [explode_mm](assembly.md#exploded-views-and-verification) controls remain useful for illustrations without path checks.

## What a pass covers

Feta considers eligible moves in a stable order, preferring accessible fasteners, the requested direction and short exits from the assembly bounds. It tests the continuous straight path to the exterior by projecting triangle pairs onto a plane perpendicular to travel and comparing their depth over the overlap. This handles obstructions between keyframes and paths through actual holes. The method allows sliding contact. It treats differences within four times single-precision epsilon scaled by axis extent or coordinate magnitude as contact. Work limits on hierarchy visits and projected pairs stop unusually expensive searches with an error.

After choosing the removal order, Feta lays out the parts in reverse order. Each parked part clears the bounding boxes swept by later movements. This can leave extra space around curved or hollow parts. If the planner gets stuck, it returns the partial order and blockers with `pass: false` and withholds the scene and motion.

The checks cover straight, world-axis translations of tessellated solids. Hinged, twisting, flexible and multi-part coordinated removals need a separate [motion plan](motion.md). Verify tool access, thread engagement, joint release, wire slack, gravity, supports and real tolerances separately. The speaker has smooth shanks to illustrate withdrawal after release. Its animation does not simulate unscrewing.
