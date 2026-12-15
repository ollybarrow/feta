---
name: feta-team-build
description: Split a complex Feta 3D model into independently owned components, delegate them to modelers in a common coordinate frame, and assemble or revise their editable results.
---

# Build a model with a Feta team

Use the team workflow when components can be authored independently. A small single-piece edit can go straight through `feta build`. For an existing team project, revise its component sources and use `feta assemble`.

For a visual replay of a saved model, use [Swarm](../../../docs/live.md#watch-a-swarm-replay) with the desktop build. Run `feta live PROJECT --swarm` or add `--movie NEW.mp4` with FFmpeg available. Label the motion as a reconstruction. Several cursors can represent one modeler.

## Agree on the assembly

Give the planner the subject, target dimensions, pose, visual references and delivery format. Define metres, +Y up, a common origin, the direction of each remaining axis, and which face is the front. Specify contact points numerically. A shade and lamp arm, for example, need the same socket position, joint radius and axis. Share a small named color palette.

Assign one owner to each component. Put a joint or seam under one owner and give both neighbors the same mating coordinates. For reference-led work, a useful split is shell geometry, surface features, and independent matched-camera review. A marking or a glass opening can depend on the final shell. Publish the revised shell and the shared projection before generating dependent masks.

## Keep assembly measurements independent

Native Studio's surveyor defines the frame and measurable interfaces before modeling. Use the prefix in each check for actual primary geometry. Give each wheel, foot or other contact a separate mesh and its own space on the ground. Use a shared selector for the full set, then one nested prefix per row to preserve both coordinates. Keep trim outside those prefixes. Reported failures refer to the current exported GLB. Fix the source and its dependent attachments, regenerate the scene, and run `feta audit check.glb .studio-inputs/measurements.json`. Retain the original plan through repair and review.

## Run with agents

For a limited run, choose `--mode sketch` or `--mode studio` and set `--max-calls` and `--max-seconds` to the requested budget. For competing designs, see [generation modes](../../../docs/quality.md). Follow [the timeline](../../../docs/live.md) with `feta live PROJECT --json`. Check the root `status.json` for acceptance and the selected design before handing off the root GLB.

Keep the native Packed GLB as the full-detail delivery. Use the same editable scene with `feta build scene.json --standard -o standard.glb` for viewers without meshopt support. Studio with an explicit `--blender` renderer uses Standard for both review and delivery.

For independent assemblies, use `feta studio "brief" --parallel 3 -o NEW_DIR`. Pick 2–4 jobs that can finish their own surfaces and trim concurrently. Supply the original references and style as usual. Studio saves `team.json` with the survey, validates each job locally and retries only affected jobs before merging. Inspect `components/<id>/status.json` for progress. The assembled candidate must pass the frozen measurements and independent visual review. Deliver `source/scene.json` with the GLB because whole-model repairs can supersede the individual component inputs. Use the accepted project's `elapsed_ms` to compare total times.

For a reference-led model that needs surface finishing and independent inspection, use `feta studio "brief" --reference reference.png -o NEW_DIR`. The author uses Feta's native section lofts, lathes, radial patterns and custom meshes. The finisher adds surface details and PBR materials to the same editable scene. Studio compiles that scene and renders the actual GLB for the reviewer, and corrections stay inside the same invocation. Describe the intended finish in the brief, particularly when the reference shows only one part of the subject. If the user points to a finished example, pass its rendered image via `--style` to give every role the same visual target. See the [Studio walkthrough](../../../docs/studio.md) for prerequisites and output paths.

## Plan separate jobs with the team command

From a checkout with a Rust toolchain, build with `cargo build --release --locked`. Add `--agent claude` for Claude Code. The following uses the installed, signed-in Codex CLI to plan and launch up to four modeling workers concurrently. A fresh output path keeps earlier revisions available.

```sh
target/release/feta team "Build a desk lamp. Use two jobs, support and shade. Put the socket center at [0,0.28,0] metres with its axis along +Y." -o out/team-lamp
```

For an integration that supplies its own agent, append `-- WORKER [ARG...]`. The worker reads one JSON object on stdin. A planner returns a name, a shared frame string and an ordered list of jobs with a lowercase ID and a brief. A modeler receives its job, the whole plan, the original brief and the scene schema. Its response is one native Feta scene in world coordinates. When acting as that worker, return the requested JSON to the calling harness.

On a modeler retry, read `correction.error` for the reason Feta rejected the component and `correction.previous` for the rejected response. If including the response would exceed the request size limit, Feta sets `correction.previous_omitted`. Return the complete corrected component scene. Keep the job's frame, interfaces and valid parts. A worker that attaches a reference image should attach the same image on every attempt. Feta allows two corrections per job and records the attempt counts in `status.json`.

For an existing host with its own subagent tools, the coordinator can dispatch those jobs itself. Save the plan as `plan.json` and each native scene as `jobs/<id>.json`. For example, this complete plan expects `jobs/support.json` and `jobs/shade.json`:

```json
{
  "name": "Inspection lamp",
  "frame": "Metres, +Y up. Base at origin. Arm ends at [0,0.28,0] along +Y.",
  "jobs": [
    {"id": "support", "brief": "Base and arm through the shared socket."},
    {"id": "shade", "brief": "Shade centered on the socket, opening down."}
  ]
}
```

Use 2–12 jobs with distinct IDs matching `[a-z][a-z0-9-]{0,31}`. Each job file has the `version`, `name` and `parts` fields described by `feta schema`. Part names are local to the job. Feta prefixes the job ID when it joins the meshes. Specialist artwork, UVs and renderer-specific finishing can run as a separate project step after geometry assembly.

## Assemble and inspect

```sh
target/release/feta assemble out/team-lamp -o out/team-lamp/model.glb
target/release/feta assemble out/team-lamp -o out/team-lamp/preview.png
```

Use these commands after editing a job file. They invoke no inference. The plan and job files remain the source for team edits. A successful `team` run also provides a joined `scene.json` when it fits the single-scene limits. Each job permits up to 512 parts, the whole assembly permits one million vertices, and a namespaced part name must fit 128 UTF-8 bytes.

Inspect mating surfaces and component orientation on the assembled export. Send a correction back to its owner with the exact view, coordinates and expected change, then reassemble. Deliver the GLB alongside the editable project and a preview rendered from that revision.

If modeling attempts run out, open the recovery directory printed in the CLI error. Its `status.json` identifies the failed jobs and their errors. Keep the accepted `jobs/<id>.json` files, supply a valid scene for each missing job, then run `feta assemble` against that directory to build the completed model.
