# Feta Studio live view

Watch an agent team build a model, pause the run to change direction, or reopen a saved project to inspect every checkpoint. The window uses the same native GPU renderer as [interactive orbit](gpu.md). It reads Studio files locally. Opening a project for replay makes no agent calls.

![Feta Studio showing the orange radio and its revised teal cabinet with a brass star](images/live-radio.png)

## Start or attach

Build with Rust 1.88 or newer on a desktop with a [supported graphics adapter](gpu.md). To generate a model, [choose an agent](studio.md#choose-an-agent) such as Codex or Claude Code. The [quality mode](quality.md) controls the number of designs and caps on agent use.

```sh
cargo build --release --locked --features live
target/release/feta studio "A portable 1960s transistor radio with an orange enamel case, cream speaker grille and brass controls" \
  --mode studio --parallel 2 --live -o out/radio
```

Add `--live` to open a window and run the agents in the background. Closing the window detaches the UI. Keep the launching terminal open until the generation finishes. Stop a job with the Stop button or the cancel command. If the job is paused, resume or cancel it before leaving.

Attach from another terminal or reopen a completed project, including a Studio project created before live controls existed.

```sh
target/release/feta live out/radio
target/release/feta live out/radio --frame 2 --owners
target/release/feta live out/radio --compare --snapshot out/review.png
```

The last command opens the native window, saves a PNG after both models load and closes it. It requires a display, two checkpoints and an unused PNG path. The default build supports [headless access](#work-without-a-display).

## Watch a swarm replay

Click **Swarm** in the viewport or open a checkpoint from the command line. A ten-second replay shows the geometry coming together. It uses the saved model and makes no agent calls.

```sh
target/release/feta live out/radio --swarm
target/release/feta live out/radio --frame 2 --swarm --snapshot out/assembly.png
target/release/feta live out/radio --swarm --movie out/assembly.mp4
```

- Feta groups nearby parts that came from the same modeler. Several pointers can share one modeler's color. Names come from the actual team files. Unassigned parts use gray. If there is no team, Feta animates the geometry without attributing it to anyone.
- The pointers and timing are a staged reconstruction. The checkpoint provides the geometry and ownership. The replay order groups large shapes and nearby details for visibility. It does not record anyone's mouse movements or measure how long a model took to create.
- Blue placement guides show the projected group bounds. Millimeter tags show the group's longest axis-aligned dimension in model space. For the formal geometry checks, return to the inspector.
- Press **Space** to pause or resume. Drag the playback bar to scrub, change speed with **1×**, toggle guides with the square icon, or restart with the circular arrow. Orbit, zoom and pan work during playback. **Esc** returns to Studio.
- Add `--live --swarm` to a new Studio run to show a replay as each checkpoint becomes available. Return to Studio to redirect the team or compare revisions. Replaying or pausing the presentation leaves the underlying job running.

A swarm snapshot captures a fixed moment at 42% of the animation. The optional movie command uses FFmpeg with the libx264 encoder on your PATH. It records 300 frames at 30 fps, without audio, in a native window. Use a new output path and keep the window open until it closes. The export can take longer than playback. Studio renders the 3D geometry on the GPU for every frame. Interactive playback and PNG capture work without FFmpeg.

## Read the timeline

- Each validated component adds a checkpoint in completion order. Feta uses the shared coordinate system and the original order of parts. A failed assembly with conflicting contributions is labeled separately. The viewer waits for a checkpoint before showing a worker's output.
- Click or drag along the timeline, use the arrow keys or play a replay. **Follow latest** returns to the newest frame. Scrubbing leaves the active team's work untouched.
- Drag to orbit, scroll to zoom and right-drag to pan. Double-click to fit. **Compare** links the camera across the current and previous checkpoints. Both use the same scale and framing.
- **Agents** colors each part by the team member who supplied it. The sidebar is the key. Unassigned parts, including some additions made during repair, are neutral.
- Select a measurement to highlight its parts. Component measurements come from preview geometry and only cover applicable checks. A combined round shows the audit of its actual export.
- **Issues + repairs** shows failed or explicitly named parts in red. Amber marks other parts changed or removed in the next repair. A written criticism without an identifiable part stays in the review list. Amber alone does not prove a defect.
- In a competition, choose a design from the header. The automatic selection follows the current winner or latest available candidate. Read the decision and proposed refinements in the sidebar.

## Give a new direction

Pause at a checkpoint, type a change and press **Redirect**. Resume when ready. A redirect also works while running. Studio records the change in `control.json`, interrupts active workers and supplies the revised instructions to the team. A local build or render can finish first. A paused run still uses wall time. Previously completed rounds remain available for comparison.

Keep the change compatible with the survey. For example, change a case finish or add a badge while keeping mounting points. After the survey freezes, changing a checked dimension needs a new project. The new revision has to pass the measurement and visual checks before publication. Queued changes cannot modify a closed project.

## Work without a display

These commands use the default Rust binary, including on a headless ARM64 Linux machine. Use a shared Studio directory with read access for inspection and write access for controls. A separate machine still needs the Studio project files and an active generator to accept commands.

```sh
cargo build --release --locked
F=target/release/feta
$F live out/radio --json
$F live out/radio --frame 2 --json
$F live out/radio --frame 2 --owners --export out/team.glb
$F live out/radio --frame 2 --export out/radio.step
$F live out/radio --defects --export out/diagnostic.glb
$F live out/radio pause
$F live out/radio redirect "Change the cabinet to ocean teal. Keep the grille and add a small brass star."
$F live out/radio resume
```

Use `feta live PROJECT cancel` to stop the run. The JSON response includes project state, candidates, control state, job statuses and frames. Frame numbers start at 1. Detailed partial measurements and repair counts are computed for the requested frame, which defaults to the latest. Use `--select 'part.*'` to inspect a part group. A plain `--export` to `.glb` copies the original checkpoint GLB when available. Overlays require GLB and produce a separate, recolored model. Choose any [exchange or drawing format](exports.md) such as `.step`, `.3mf` or `.pdf` to export the selected checkpoint. A draft or rejected checkpoint is never an approved handoff just because you exported it.

## Try a 64-bit Raspberry Pi

Use 64-bit Raspberry Pi OS and start with the default build. A small CPU render is a quick way to check the machine without a display, network connection or AI account once Feta is built. From the checkout, with Rust 1.88 or newer, run the following in a fresh output directory.

```sh
cargo build --release --locked --jobs 1
F=target/release/feta
mkdir -p out/cart
$F build examples/cart.json -o out/cart/model.glb
$F audit out/cart/model.glb examples/cart-measurements.json
$F render out/cart/model.glb --studio --size 640x400 --samples 4 --bounces 1 -o out/cart/render.png
```

We tested the headless binary on 64-bit ARM Debian Linux in Docker with two CPUs and no GPU. A 507-part motorcycle rebuilt byte for byte and passed 24 measurements. Its 3840 × 2160 CPU render at four samples and one bounce used about 662 MiB at peak, including container cache. Compiling Rust, generating new models with Codex and running the live GPU window have separate requirements. Physical Pi performance and graphics drivers remain untested.
