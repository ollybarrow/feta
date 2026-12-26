# Mechanical Pippin

Push the unicorn by its frame. Each turn of the wheels swings the four legs through a stride. Every second turn completes one wingbeat. The wheels carry the weight. The feet swing above the surface.

The [original Pippin](push-toy.md) prescribes the gait, including knee bends. This separate design replaces those bends with four one-piece slotted legs, two keyed axles, three spur gears and a sliding yoke. Start with **Simulate**. Drag the toy in either direction, tap it to coast or use the arrow keys. Choose **See inside** to watch the train. **Build it** plays the assembly sequence. Pause or step through it, drag the background to orbit and pinch or scroll to zoom. These actions leave the design unchanged.

**Adult mechanical prototype.** The model has exposed gears, pinch points, projecting rods, small parts and a horn. Keep away from children. The checks cover nominal geometry and motion. Physical fit, push force, stability, wear and toy safety are unverified.

## Drive and checks

The [Claude 3D Builds example](https://claude.com/resources/articles/claude-3d-builds) from 21 December 2026 shows a geared push unicorn. Its brief asks for home printing. We used that task for an original design. The following measurements apply only to Feta's model.

- A nominal 80 mm rolling diameter gives 502.65 mm travel for two axle rotations. The rear 20-tooth pinion turns a 40-tooth centre gear which turns the front 20-tooth pinion. Feta fits the involutes at 67.5 mm centre distance with module 2.25 mm, 8 mm face width and 0.5 mm requested backlash.
- Each wheel drives its leg directly with a crank pin 17 mm off centre. The slot passes through the crank centre and the hip, 67 mm above the axle. Opposite corners swing together. Peak-to-peak swing is 29.4° with at least 2.9 mm nominal hoof clearance.
- A 12 mm eccentric on the centre gear drives the yoke through 24 mm. A transverse pin slides in opposing levers on hinges 24 mm either side. Each wing swings through 53.1°. Reversing wheel travel retraces the linkage.
- The [client](../examples/agents/mechanical_pippin.py) binds the selected wheel, surface point, revision and source digest. It adds the legs and wing assemblies, checks the approved definitions and GLB bounds, and [reopens the moving GLB](../examples/agents/clockwork/audit.py). At 481 poses it checks joint ownership, slot centrelines, floor clearance and cross-joint triangle intersections, excluding paint.
- A [separate test](../examples/agents/clockwork/meshing.py) projects the installed tooth triangles. At 25 phases over a pitch, both meshes clear at the nominal angle. Holding the centre gear fixed and turning either pinion by ±1° produces interference in all 100 trials. This checks engagement at fixed centres. See KHK on [tooth geometry](https://khkgears.net/new/gear_knowledge/gear_technical_reference/calculation_gear_dimensions.html) and [backlash](https://khkgears.net/new/gear_knowledge/gear_technical_reference/gear_backlash.html).

Playback solves ideal rigid linkage positions. It assumes rolling without slip and omits backlash take-up, loads, friction and compliance. Sampled intersections cannot rule out every between-sample contact. Assembly offsets illustrate part order and do not certify insertion paths.

## Print and build

Use the [workshop notes](pippin-workshop.md) alongside the 16 steps. Print the fit coupon first. The six 220 mm beds contain the full set of 46 prints. Supply 19 stock items separately. The head and tail are solid blanks with painted details. The assembly GLBs include simulated paint and hardware. Slice the supplied STLs.

## Agent reproduction

Run the [headless example](../examples/agents/mechanical_pippin.py) in a fresh output directory. It replays one interpretation of a plain-language brief. Editing stays with the agent. The example uses Feta MCP for fitting gears, scene revisions, measurement, validation and motion export. Python constructs and packs the custom solids. The optional viewer needs local Three.js and esbuild. Tested with Python 3.12 on Linux.

```sh
python3 -m pip install numpy scipy shapely==2.2.0 trimesh==5.2.6 manifold3d==4.0.0 mapbox-earcut==2.1.0 python-fcl==0.7.0.11 rtree==1.4.1
npm install --prefix out/player --no-audit --no-fund three@0.180.0 esbuild@0.25.12
python3 -B examples/agents/mechanical_pippin.py target/debug/feta -o out/kit --modules out/player/node_modules
```

Omit npm and `--modules` for a headless run. With the bundle, open `Pippin.html` offline in a WebGL 2 browser. Append `#drive` or `#build` for direct entry. With Python Playwright and Chromium installed, run `python3 tests/mechanical_pippin.py out/kit/Pippin.html`. Set `CHROMIUM` to use a system executable.

| Output | Use |
| --- | --- |
| `scene.json`, `model.glb`, `Drive.glb` | Named scene, static review and animated assembly in metres |
| `request.json`, `gears.json`, `motion.json`, `report.json` | Bound brief, preliminary gear fit before keying and cutting the final bores, joint plan and measurements |
| `build.json`, `assembly.txt`, `hardware.csv` | Assembly order, instructions and stock cut list |
| `fit-first.stl`, `plates/`, `parts/` | Fit test, complete sets by plate and individual replacements in millimetres |
| `parts.csv`, `manifest.json` | Part sizes, colours, orientations and bed positions |
