# Animate parts in 3D

Pick parts on a model, put them on hinges or sliders and set keyframes while watching them move. Feta packages the mesh and timeline in one HTML file. A collaborator with a WebGL 2 browser can work offline and return a small [motion plan](motion.md) for an agent to check and render.

![The Signal 33 tonearm swinging into position, with its pivot and four joint tracks visible in the motion editor](images/gallery/signal-motion.png)

When a motion has clearance checks, [open it in clearance review](motion-review.md) to inspect the closest points and compare a second plan in this editor.

## Switch a record player to 45 RPM

From the repository root, build Feta and load the [Signal 33](../examples/motion/deck.json) with its [startup sequence](../examples/motion/deck-motion.json). Choose new output paths throughout.

```sh
cargo build --release --locked
export PATH="$PWD/target/release:$PATH"
mkdir -p out
feta animate examples/motion/deck.json examples/motion/deck-motion.json --editor out/deck.html
```

1. Open `out/deck.html` locally and press **Play**. The start button sinks, the record spins up, the arm swings in and the stylus drops. **Guides** toggles the selected parts and joint axis.
2. Click the last diamond on **platter** at 4 seconds. Change **Angle** from `-720` to `-958` and press Enter. The record reaches −40° at 0.6 seconds. Another 918° over the remaining 3.4 seconds gives 270° per second, or 45 RPM. Keep **Linear** for constant speed after startup.
3. Scrub to 1.8 seconds. Select **cue** and check its parent, **swing**. The needle moves down around a pivot that turns with the arm. Drag a diamond to change the timing and use **Undo** to restore it.
4. Choose **Export motion**. Save the downloaded `motion.json` as `out/motion.json`. The page keeps edits in memory until you export. **Open JSON** restores a download for the same parts and checks.

Run the checks and bake the animation. Inspect `out/deck/report.json` for the four travel checks and the attachment between the arm hub and its pin. The browser checks joint limits and timing. Only native export evaluates the plan's acceptance checks, which sample motion at discrete times.

```sh
feta animate examples/motion/deck.json out/motion.json -o out/deck
feta pose out/deck/model.glb --time 1.8 -o out/arm.glb
feta video out/deck/model.glb --play --storyboard examples/motion/deck-film.json -o out/deck.mp4
```

The last command needs FFmpeg. The [four-shot storyboard](../examples/motion/deck-film.json) follows the arm and cartridge across a 60-frame film. To reframe it, use the [shot director](video-director.md) on the baked clip.

```sh
feta video out/deck/model.glb --play --storyboard examples/motion/deck-film.json --director out/shots.html
```

## Start with a static model

Omit the plan to start a three-second clip at 24 FPS. For example, run `feta animate examples/motion/deck.json --editor out/blank.html`. You can also use a semantic snapshot or a [static GLB](mechanics.md). Keep the original source for export. The HTML contains extractable geometry, part names and the motion plan. Check it before sharing.

- Drag to orbit, Shift-drag to pan and use the wheel to zoom. **Fit** frames the current pose and the visible trajectory. Hide **Guides** to fit only the current pose. Click a visible part or choose it from **Selected part**.
- Add a **Hinge** or **Slider**. The initial three keys move the part out and back. Set the axis with X, Y or Z or enter a direction vector. For a hinge, choose **Part centre**, type the pivot or use **Pick point** on a visible surface. The editor converts the hit back to the original model coordinates.
- Select an unassigned part and attach it to the same joint to move several pieces together. Each piece belongs to one joint. For compound motion, set the second joint's **Parent** to the first. A child inherits the parent's movement.
- Click a track to seek. Drag diamonds to retime by frame, or hold Shift for finer timing. At a diamond, **Key time** moves that key. Between keys, **Seek** changes the playhead. Use the previous and next frame buttons for small steps.
- Changing **Angle** or **Travel** creates or updates a key. **Add key** holds the current value at that time. Angles use degrees. Travel and pivot inputs use millimetres, converted to metres in JSON. **Seconds** stretches the whole timeline. **FPS** changes the sample rate.
- **Undo** and **Redo** treat a drag as one change. Use Ctrl or Command with Z to undo and add Shift to redo.

## Inspect a trajectory

Select a moving part. With **Guides** on, the dashed line traces the centre of its rest bounding box through the motion of its parent joints. For a parent without any parts, the editor tracks the first available descendant. Diamonds mark keys on sparse tracks. Dense paths use a limited number of samples, and a rotation about the centre can leave it stationary.

To inspect a [turn through a gap](motion-turns.md), choose **Trace point** and click a spot on a moving part at any pose. The mint dot follows that surface point through the clip, including parent motion. Pick another spot or choose **Reset trace** to restore centre tracking. Changing parts clears the point. This visual aid stays in the editor and leaves the pivot and exported plan unchanged.

Use the [path planner](motion-paths.md) to generate a route and open it here. Moving a key redraws the trail immediately. This visual guide shows one point, so check clearances with the original model before accepting a new plan.

## Exchange plans with agents

```text
feta animate SOURCE.json|MODEL.glb [PLAN.json] --editor NEW.html
```

Use literal hinge and slider plans. Feta expands part selectors, group membership and exclusions against this model into explicit `part:` names. Rebuild the page when the geometry or membership changes. Existing drives follow their source keys and keep their ratio and offset. Edit drive definitions and checks in the original JSON, then regenerate the page. Use the [native workflow](motion.md) for links, expressions, parameter overrides, geometry edits and repairs.

The editor requires a new `.html` file, with at most 48 MiB of mesh buffers, 16,384 mesh instances, 16 MiB of motion JSON and 64 MiB overall. A clip can have up to 120 joints and 120 seconds at 1–120 FPS, subject to the [motion sample limits](motion.md). Increase FPS if a hinge turns 180° or more between samples. Use a native pose or [film frame](animated-films.md) to check the final shading and framing.

## Preview and editing references

Feta samples the union of frame times and authored keys, including smooth easing. Between samples the editor follows the [glTF 2.0 animation interpolation rules](https://github.com/KhronosGroup/glTF/blob/5fee79829eb718a9a62c5913de82ef0b02f81f05/specification/2.0/Specification.adoc#L3407-L3454) for linear translation and shortest-arc rotation ([8 December 2026 snapshot](https://github.com/KhronosGroup/glTF/commit/5fee79829eb718a9a62c5913de82ef0b02f81f05)). Grouping a key drag into one undo step follows the [animation track editor](https://github.com/godotengine/godot/blob/4.8-stable/editor/animation/animation_track_editor.cpp#L6382-L6444) in [Godot 4.8, published 10 December 2026](https://github.com/godotengine/godot/releases/tag/4.8-stable).
