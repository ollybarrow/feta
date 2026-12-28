# Feta Cheese 3D changelog

## Unreleased

[Compare main with v0.1.0](https://github.com/ollybarrow/feta/compare/v0.1.0...main)

### Added

- [Illustrated assembly guides](docs/assembly-guide.md) turn a named model, CSV inventory and assembly plan into a searchable PDF, labelled step pictures and an offline page. Use the `build-diagrams` skill to prepare the plan and `feta guide check` to catch stale instructions and artwork.

- Agents can [fit assembly clearances](docs/fit-clearance.md) with `scene_fit_clearance`. One recipe step moves selected parts within a travel limit and checks every neighbour in the native model and reopened Packed GLB.

- Agents can [fit closed solids from filled section drawings](docs/solid-sections.md) with `fit_solid_sections`. One recipe step per part follows both edges, preserves changing thickness and checks the native and exported meshes. Flat edges shared with curved profiles now avoid collapsed cap triangles.

- [First-layer placement](docs/first-layer.md) can now balance curved solids on separate edges when no sampled face works. Feta rechecks the same contact area and balance limits in each exported 3MF.

- Agents can [loft editable surfaces from section drawings](docs/section-drawings.md) with `fit_surface_sections`. Feta traces the profiles, fits a shared spline and checks every measured column against both native and exported geometry.

- Agents can [fit curved parts from partially visible dot grids](docs/partial-views.md). With one complete reference, `fit_surface_views` matches dots in tilted or obstructed views and rejects ambiguous matches or gaps in coverage before changing the assembly.

- Agents can [orient curved parts for printing](docs/first-layer.md) with the new `firstLayer` option on `print_plates`. Feta searches tilted poses and rechecks the section area and balance margin in each exported 3MF.

- Agents can [give fitted surfaces a wall](docs/thicken.md) with `scene_thicken`. One recipe step turns multiple measured faces into editable solids, preserves the original profiles and checks the sampled thickness in the native model and reopened GLB.

- Agents can [rebuild curved parts from calibrated views](docs/fit-surface-views.md) with `fit_surface_views`. Feta matches ordered dots or accepts pixel grids, rejects inconsistent views and checks the editable surface in the exported GLB.

- Agents can [fit cross-lap joints](docs/fit-cross-laps.md) with `scene_fit_cross_laps`. One recipe step slots both sets of crossing panels or moves a divider and recuts its mates. Feta keeps the profiles editable and checks the gaps in the native model and exported GLB.

- Agents can [recess bolts and hex nuts](docs/flush-fasteners.md) in one `scene_fit_fasteners` step. Feta chooses a stock length and cuts both panels to keep hardware inside the outer faces, then verifies seating and clearance on the exported GLB.

- Agents can [fit openings from an angled template](docs/fit-template.md) with `scene_fit_template`. Feta corrects perspective, adds or revises editable bores and windows on one panel, and checks the native and exported walls.

- Agents can [split an oversized panel](docs/split-panel.md) into full-scale printable sections with `scene_split_panel`. Feta places dovetail seams around existing holes, checks joint clearance on the reopened GLB and returns the names for `print_plates`.

- Agents can [fit a service hatch](docs/fit-hatch.md) with one `scene_fit_hatch` recipe step. Feta sizes the opening for a group of recessed parts, fits a removable cover and four M3 fasteners, checks the withdrawal path and returns a motion plan.

- Agents can [fit vents around fixed parts](docs/fit-vents.md) with `scene_fit_vents`. One recipe step preserves existing holes, fits editable slots and checks the added open area and minimum web on native and Packed geometry.

- [Mechanical Pippin](docs/mechanical-pippin.md) adds a geared push toy with printable plates, a hardware list, a reversible cutaway simulation and a 16-step assembly guide. The example checks the moving export for pin alignment and collisions.

- [Pippin, a winged push toy](docs/push-toy.md), turns signed wheel travel into a four-legged gait and mirrored wingbeats. The headless example checks the exported animation and can bundle it into a self-contained offline simulation.

- Agents can [drive a rocker from a gear](docs/fit-geared-rocker.md) with `scene_fit_geared_rocker`. One recipe step fits six moving parts, checks the stud hole and gear clearances, and returns a motion plan that keeps the gears and linkage in sync through a full cycle.

- Agents can [fit adjustable shelves](docs/fit-shelf-pins.md) with `scene_fit_shelf_pins`. One recipe step drills blind rows in both sides, seats four pins per shelf and returns moves for changing heights without recutting the case.

- Agents can [prepare multiple print plates](docs/print-plates.md) in one `print_plates` call. Feta chooses a build face for each named part, packs at full scale and returns a ZIP with a verified 3MF per bed and a placement report.

- Agents can [hang a panel on fixed screws](docs/fit-keyholes.md) with one `scene_fit_keyholes` recipe step. Feta cuts or refits editable keyholes, checks clearance and head overlap on native and Packed geometry and returns a mounting animation plan.

- Agents can [fit a four-bar linkage](docs/fit-linkage.md) to a requested swing on fixed pins. One `scene_fit_linkage` recipe step builds or revises five editable parts, checks native and Packed bore clearances and returns a full-turn motion plan.

- Agents can [lay out mixed panels](docs/panel-cut-sheet.md) from one assembly revision on a full-size DXF with `panel_cut_sheet`. Feta checks the outlines and through cuts against native and Packed panel edges without moving the parts.

- Agents can [fit bolts and nuts](docs/fit-fasteners.md) through matching panel holes in one `scene_fit_fasteners` recipe step. Feta reselects the shortest suitable stock length when the assembly changes and checks seating and clearance in the native model and Packed GLB.

- Agents can [fit and revise a pair of spur gears](docs/fit-gears.md) on fixed pins in one `scene_fit_gears` recipe step. Feta checks bore and tooth clearances on the native and Packed meshes and returns a motion plan for the exported model.

- Agents can [fit shelf and divider joints](docs/fit-dados.md) with `scene_fit_dados`. One recipe step cuts editable grooves in both panels, follows revised shelf positions on replay and checks clearances in the native model and the Packed GLB. The example includes a cut list and a dry-fit sequence.

- Agents can generate [full-size drilling templates](docs/drill-template.md) with `drill_template`. Feta checks circular through holes on the native panel and Packed GLB, then marks their centres on A4 or Letter PDF sheets with alignment ticks and scale checks.

- Agents can [recess a panel for up to eight inserts](docs/fit-pockets.md) with `scene_fit_pockets`. One recipe step follows each insert’s position and depth, preserves enclosed through holes and checks floor contact and side clearance on the exported geometry.

- Agents can [fit two to four dimensions together](docs/joint-fit.md) with `model_recipe.fit.parameters`. Recover a window’s size and position or revise curved parts from surface measurements in one guarded revision, then replay the fitted values. The calibration example now checks locked GLB bounds even when edited and protected names share an initial.

- Agents can [fit a panel opening](docs/fit-opening.md) to a named component with `scene_fit_opening`. Follow keyed outlines, preserve earlier cuts and recheck the clearance on the exported GLB when the component moves or changes shape.

- Agents can [match mounting holes](docs/transfer-holes.md) to named parts with `scene_transfer_holes`. Replay the same recipe when the hardware moves, keep existing cutouts and check the open radius through each native and exported hole.

- Agents can [lengthen a bolt or thicken a part](docs/extend-part.md) from a fixed end with `scene_extend`. Keep the native profile editable, lock the rest of the assembly, compare both versions and check the exported GLB.

- [Equal gaps](docs/equal-gaps.md) in Build station and MCP space 3–12 named parts by their nearest surfaces. Keep both ends fixed, compare the preview and replay the saved recipe to verify every adjacent gap on the exported GLB.

- [Set a surface gap](docs/surface-gap.md) between two parts in Build station. Preview the closest points, move one part and verify the requested opening on both the edited scene and the reopened GLB with `measure_between`.

- [Move a part in Build station](docs/placement.md) by dragging an axis or entering precise XYZ offsets between two picks. Compare positions, save an editable scene and replay the move through MCP to check the locked parts and exported GLB.

- [Measure two points](docs/viewer-measure.md) in Build station, snap to visible vertices and save surface checks or a change request. The new MCP example adjusts the span by moving one part and verifies the exported GLB.

- [Fit a missing dimension](docs/recipe-calibration.md) with `model_recipe.fit`. One guarded transaction can rebuild dependent parts from named surface measurements, verify separate points on native and Packed geometry and reject an inaccurate revision.

- [Compare revisions](docs/disassembly.md#compare-two-revisions) in one offline 3D viewer with `feta visualize CURRENT.json --compare BEFORE.json -o review.html`. Drag between aligned views, isolate named changes and add `--checks` to measure both revisions against the same references.

- [Surface checks](docs/surface-checks.md) verify up to 32 named parts in one `verify_surfaces` request. Open `feta visualize` with `--checks` to compare native and Packed deviations, isolate a part and save a change request pinned to its largest miss.

- [Three offline workspaces](docs/disassembly.md#switch-between-the-three-workspaces) let you inspect and edit parts in **Build station**, test motion in an expandable **Simulate** window and follow animated assembly steps in **Build it**. Switching views preserves applied edits and pauses playback.

- [Wall mount drops](docs/disassembly.md#pull-a-part-off-its-supports) let you tug a part off its supports, watch it tip and land, then select the fallen part to request an edit. Agents can check rotation clearance and floor contact without changing the exported assembly.

- [Wall mount reviews](docs/disassembly.md#review-a-wall-mount-in-use) let you lift, seat and tug a named part in the offline 3D viewer. Try the articulated snowboard demonstration or the wall cabinet. Agents can check the transfer clearances without changing the assembly or its GLBs.

- [Interactive visualisation](docs/disassembly.md#present-and-edit-a-model) opens solids or open surfaces offline with `feta visualize`. Tap a part to preview a colour, save an edited scene or hand off a change request. Assembly reviews also gain a full-screen **Present** mode with reversible steps.

- [Assembly recipes](docs/assembly-recipes.md) can now extrude profiles, turn solids, sweep tubes and fit surfaces in one `model_recipe` transaction. Lock approved parts and replace named geometry while keeping its finish.

- [Bent tubes](docs/sweep-tube.md) let agents route a hollow pipe through 3D corners with a different radius at each bend. One `sweep_tube` call returns a measured part, straight lengths, bend angles, roll and total centreline length without a CAD backend.
- [Turned solids](docs/revolve-profile.md) let agents build a shaft, pulley or bushing with tangent rounds in one `revolve_profile` call. A millimetre tolerance controls the profile and circular mesh resolution, and Packed export preserves the resulting positions.

- [Model recipes](docs/model-recipes.md) let agents chain scene edits, reuse named selections and rebuild dimensioned variants from one seed. Run `model_recipe` as a proposal or commit a checked assembly in one undoable transaction.

- [Landmark registration](docs/landmark-registration.md) lets agents align a part or assembly to measured XYZ pairs. `register_landmarks` checks the fit and optional independent samples on the native model and Packed GLB before returning a scene.
- [Profile extrusion](docs/profile-extrusion.md) lets agents build an editable solid with rounded corners, bores and slots in one proposal. Set the curve tolerance in millimetres or reuse a resolved sketch from the profile tools.
- [Measured surfaces](docs/spline-surfaces.md) let agents fit editable curved panels to XYZ grids and check reference points against live geometry and exported GLBs. Inspect the worst offset in millimetres or compare exports with a deviation map.
- [Joint timing](docs/joint-timing.md) lets you check speed and acceleration limits, extend short moves while preserving holds and inspect joint peaks in the offline review.
- [Cartesian goals](docs/cartesian-goals.md) let you route an arm between timed tool positions and optional rotations without prescribing joint angles. Compare detours and inspect each stop’s error in the offline review.
- [Joint path planning](docs/joint-paths.md) lets an articulated arm find a detour between timed poses. Use `route-joints` or `plan_joint_path` to keep joint limits and drives, compare clearances offline and export the checked animation.
- [Pose tracking](docs/inverse-kinematics.md#control-orientation) lets `solve-motion` and `solve_motion` control a part’s orientation along a 3D path. Compare position and angle errors in the offline review or film the six-axis camera example.
- [Inverse kinematics](docs/inverse-kinematics.md) lets you give a moving part a path in 3D. Feta solves the joint keys, can refine the path between frames and compares the original and solved motions offline. Agents can call `solve_motion`.
- [Motion envelopes](docs/motion-envelope.md) turn a moving assembly's travel into editable keep-out boxes and a static GLB. Slice the reserved space in an offline 3D review or use `motion_envelope` to route another part around it.
- [Automatic acceleration and braking](docs/motion-ramps.md) let you set speed and acceleration limits for coordinated moves. Feta times each slide and turn, waits at rest points and plots the planned speeds in the offline review.
- [Coordinated turns](docs/motion-rotors.md) let assemblies rotate around moving pivots, wait for other parts and resume on cue. Inspect signed angles and jump to waypoints in the offline review.
- [Motion coordination](docs/motion-coordination.md) schedules two to four assemblies on crossing paths. Compare simultaneous starts with the scheduled move offline, inspect waits and export a checked animation. Agents can call `coordinate_motion`.
- [3D clearance review](docs/motion-review.md) lets you scrub through collisions, inspect the closest points and compare a proposed fix offline. Agents can use `review_motion` to find violations between frames.
- [Automatic turns](docs/motion-turns.md) let assemblies rotate through narrow openings, hold a required orientation at waypoints and return to their starting angle. Trace any moving surface point in the offline editor to inspect the swing.
- [3D motion planning](docs/motion-paths.md) finds detours for moving assemblies around fixed obstacles. Use `route-motion` or `plan_motion_path`, inspect the trajectory in the offline editor and export a checked animation.
- The [3D motion editor](docs/motion-editor.md) lets you pick parts, set pivots and animate hinges and sliders on a timeline offline. Export a motion plan for Feta to check, bake into a GLB and film.
- The [offline shot director](docs/video-director.md) lets you frame moving parts in 3D, preview camera moves and rearrange cuts. Export the storyboard for Feta or an agent to render.
- [Offline callout editor](docs/video-editor.md) lets you click moving parts, drag labels and trim their timing in a self-contained HTML preview. Export the cue sheet for Feta or an agent to render.
- [Tracked callouts](docs/video-callouts.md) label moving parts in stills and films. Preview them through MCP or JSON Lines and export the clean frame and transparent graphics for editing.
- [Render passes](docs/render-passes.md) let you isolate moving parts for compositing. Export colour, 16-bit depth, normals, part IDs and masks together, scrub them offline or request individual layers through MCP and JSON Lines.
- [Material variants](docs/looks.md) let people and agents export multiple finishes in one GLB, compare them in an offline gallery and select one for stills or films.
- [Animated product films](docs/animated-films.md) let joints move while the camera cuts between shots. Render a motion plan or replay a Feta GLB, track moving parts in close-up and preview poses from MCP or JSON Lines.
- [Product realism](docs/realism.md) adds studio lighting, material finishes and cinematic focus to stills and films. Match approved keyframes locally or request one Nano Banana 3 edit, protect named parts and review flicker warnings.
- [Product films](docs/video.md) turn scenes and GLBs into MP4s with orbit loops, push-ins and editable multi-shot storyboards. Target named parts, frame vertical or 4K shots and preview individual frames through the CLI, MCP or JSON Lines.
- [Parametric CAD](docs/parametric-cad.md) rebuilds sketches and solids when dimensions or formulas change. Check [assembly constraints](docs/assembly.md) and inspect the removal order in an [animated exploded view](docs/disassembly.md).
- [Export options](docs/exports.md) include faceted STEP, binary STL, OBJ, 3MF and dimensioned drawings. The optional [CAD kernel](docs/cad.md) writes precision STEP and IGES for supported shapes.
- [Print preparation](docs/printing.md) supports filament and resin workflows. Check wall thickness, overhangs and [dimensional tolerances](docs/tolerance.md) before fabrication.
- [Wiring harnesses](docs/wiring.md) support connectors, splices and ties. [Automatic routing](docs/autorouting.md) avoids obstacles, and [PCB checks](docs/pcb-checks.md) help catch layout problems.
- [Studio](docs/studio.md) can build assemblies in parallel and check the result against measurements. [Model history](docs/model-history.md) lets you branch and replay edits.
- [Rendering](docs/rendering.md) supports 4K previews and transparent or solid backgrounds. [Visual review](docs/visual-review.md) identifies the part under a pixel and shows which parts hide a feature.
- [Agent setup](docs/agent-interfaces.md) now covers Claude Code and compact MCP clients. Optional chat startup hooks check GitHub for updates.
- Agents can [find tools by task](docs/agent-toolkit.md), plan workflows, recover [project decisions](docs/project-memory.md) and use [explicit units](docs/units.md). [Guarded edits](docs/guarded-edits.md) let agents test changes against design requirements before applying them.

### Changed

- The [offline viewer](docs/disassembly.md#switch-between-the-three-workspaces) now shows real part thumbnails, dimensions on hover and a searchable Parts drawer for larger models. Preview colours with swatches, snap to axis views and see the current piece in each assembly step.

- [Wall mount playback](docs/disassembly.md#measure-live-playback) uses a lighter 3D preview during motion on software WebGL drivers. The camera follows falling parts earlier to keep the landing in view. Pausing restores full detail. Picking and exports still use the original geometry.

- Native GLB exports now default to Packed and require a viewer with meshopt support. For a core glTF 2.0 viewer, run `feta build scene.json --standard -o model.glb`.
- The source layout test now enforces a [200-line limit](CONTRIBUTING.md#keep-source-files-focused) for hand-written source files.

### Fixed

- [G-code inspection](docs/printing.md#inspect-an-existing-job) and sliced job previews now follow the selected firmware’s extrusion mode. This fixes incorrect filament estimates and missed out-of-bed warnings after positioning changes on Klipper and RepRapFirmware.
- Parallel modeling jobs no longer hang when another worker keeps an output pipe open.
- Studio checks each assembly for invalid textures before combining parts, so it can retry only the affected job.

## [0.1.0](https://github.com/ollybarrow/feta/tree/v0.1.0) — 2026-12-11

### Added

- Create editable scenes with named parts, render PNG previews on the CPU and export colored GLB models.
- Work through the CLI, a persistent JSON Lines session or an MCP server over standard input.
