# Feta documentation

Start with [a desk lamp from a prompt](first-model.md) or [replay a complete motorcycle conversion](../benchmarks/meridian-650/scrambler/).

## Model and edit

- [Scene format](model-format.md) covers named shapes, surfaces, textures and projected detail.
- [Bent tubes](sweep-tube.md) turn 3D waypoints into a hollow part with a bend schedule and developed length.
- [Turned solids](revolve-profile.md) build shafts and bored parts from rounded cross-sections with a surface tolerance.
- [Model recipes](model-recipes.md) rebuild checked assemblies from a seed scene and numeric inputs. [Generate and revise parts](assembly-recipes.md) in the Caldera intake and adjustable display case examples.
- [Model history](model-history.md) covers semantic groups, locks, edit batches, diffs and merges.

## Work with agents

- [Guarded editing](guarded-edits.md) shows how to select a part, predict the effects of changing it and test a repair before committing.
- [Compact context](agent-context.md) and [recovery hints](error-recovery.md) help agents work with limited context and handle failed calls.
- [Studio](studio.md) coordinates modelers, reference images, measurements and independent visual review.
- [MCP and JSON Lines](agent-interfaces.md) connect an agent to a live modeling session.
- [Agent instructions](../AGENTS.md) link the reusable skills for team builds, reference fitting and GLB delivery.

## Inspect and export

- The [product film guide](video.md) covers camera plans, close-ups of named parts, frame previews and headless MP4 export.
- [Animated films](animated-films.md) pair motion plans or animated Feta GLBs with a camera storyboard and track moving parts.
- The [3D path planner](motion-paths.md) routes an assembly around obstacles and [turns it through narrow openings](motion-turns.md).
- [Joint timing](joint-timing.md) checks speed and acceleration on arm routes. Retain fixed deadlines or give each move enough time and inspect the retimed motion offline.
- [Cartesian goals](cartesian-goals.md) let you specify where a tool must be and when. Plan a three-station transfer, check target errors offline and film it from five angles.
- [Joint path planning](joint-paths.md) finds a route between timed arm poses. Compare a blocked swing with the automatic lift, replay the animated GLB and film the transfer.
- [Inverse kinematics](inverse-kinematics.md) converts timed positions and optional orientations into joint keys. Try the [six-axis camera rig](inverse-kinematics.md#control-orientation). Compare the original and solved paths offline.
- [Motion envelopes](motion-envelope.md) turn a moving selection into editable keep-out boxes. Inspect the motion and slice the occupied space in 3D.
- [Motion coordination](motion-coordination.md) times up to four moving assemblies on shared paths, including [turns around moving pivots](motion-rotors.md) and [acceleration and braking](motion-ramps.md).
- [3D clearance review](motion-review.md) shows when parts touch, where they meet and how a second motion changes the gap.
- The [3D motion editor](motion-editor.md) lets you animate parts on a timeline and turn a static model into a moving assembly.
- The [3D shot director](video-director.md) lets you orbit a model, track moving parts and arrange cuts offline.
- [Offline callout editor](video-editor.md) lets you pick parts and edit their labels and timing on a product film.
- [Tracked callouts](video-callouts.md) point to visible parts throughout a film and export the graphics as transparent PNGs.
- [Render passes](render-passes.md) export matching colour, depth, normals, part IDs and masks for a frame or an entire film.
- The [realism guide](realism.md) covers surface finishes, protected markings, reference images and film checks.
- [Landmark registration](landmark-registration.md) fits a rigid assembly to paired XYZ measurements and tests the result against independent points.
- [Fit cross-lap joints](fit-cross-laps.md) shows how to move a divider, recut both shelves and export the revised cutting sheets.
- [Recess bolts and hex nuts](flush-fasteners.md) fits stocked bolts inside an assembly while preserving material under both seats.
- [Fit openings from an angled template](fit-template.md) uses the panel dimensions to recover editable bores and windows from a single image.
- [Split a panel for printing](split-panel.md) shows how to fit a long back onto smaller beds, keep existing holes and check the joints in the exported assembly.
- [Service hatches](fit-hatch.md) shows how to fit a bolted cover and check that a circuit board and its socket can slide out together.
- [Fitted vents](fit-vents.md) shows how an agent can vent a display back around a cable channel and reuse the recipe after a reroute.
- [Profile extrusion](profile-extrusion.md) builds editable plates and rails with through holes, then checks the exported curves against known dimensions.
- [Fit a surface from calibrated views](fit-surface-views.md) reconstructs eight intake vanes and a display visor from paired images.
- [Measured surfaces](spline-surfaces.md) covers fitting an editable panel and measuring deviation on the exported triangles.
- [Measurements](measurements.md) explains how to check an exported GLB against a plan.
- [Material variants](looks.md) shows how to export coordinated finishes and compare them in an offline gallery.
- [Export formats](exports.md) covers Packed, Standard, cleanup, simplification and levels of detail.

For development and testing, see [Contributing](../CONTRIBUTING.md).
