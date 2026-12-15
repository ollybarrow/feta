# Build a finished model from one prompt

Run these commands from the checkout after [building Feta](first-model.md#build-the-current-cli). Studio uses a signed-in Codex CLI by default. [Select Claude Code or another agent](#choose-an-agent) for other setups. Briefs, reference images and renders are shared with the relevant agent sessions. Use a new output directory for each run.

Use [generation modes](quality.md) to cap agent calls and elapsed time or compare competing designs. [Watch Studio](live.md) to see each assembly, inspect measurements and redirect a running team. Both features are optional.

`feta studio` gives an independent surveyor, the artists and a visual reviewer the same brief and references. By default one agent builds a draft and another finishes it. The agents write an editable Feta scene, and Feta's Rust engine builds and inspects the exported GLB. Studio makes multiple agent calls per command.

```sh
target/release/feta studio "Build a glazed ceramic espresso machine in cream and forest green. Match the silhouette in the photo. Include the controls, group head, drip tray and maker's wordmark." --reference machine.png -o out/espresso
```

Supply another `--reference IMAGE` for a second view of the subject. Use `--style IMAGE` for a rendered example of the desired material treatment, graphic style and level of detail. The artists and reviewer receive it separately from the shape references. For example, a photo can define the shape while a scale model sets the standard for its finish. Use native Studio for dimensional checks and automatic support views. The optional `--blender PATH` retains the older visual-only review workflow and still builds geometry with Feta.

Before a native build, the surveyor works in a separate read-only session without the draft or shell access. It proposes a common frame, part names, dimensions, tolerances and a basis for each decision. Studio checks the plan, retries once on invalid input, and freezes it in `measurements.json` outside the modeling workspace. The artists receive this plan. Source edits cannot relax the checks.

Search is disabled by default. For a publicly documented product, `--research` enables web search for the surveyor alone. This instructs it to search public make and model specifications, cite sources and label estimates. Queries may leave the machine. Omit this option for private subjects. Check the plan’s sources and assumptions before relying on a dimension.

Studio compiles the canonical `source/scene.json` for every round and saves a frozen copy alongside that round’s GLB. It renders the exported GLB from the front, side and three-quarter view, with a separate detail close-up. Feta measures each draft and finished candidate, saves `rounds/<round>/audit.json`, and adds an underside and attachment sheet in `views/supports.png` for ground-contact groups. In serial mode the finisher receives draft failures. Candidate measurement failures go directly to a repair agent with the measured error, target, images and any open visual issues. A candidate must pass the frozen checks to reach visual review. A reviewer sees the current renders and references. If it finds a material visual problem, a modeling agent receives the images and feedback, edits the project and exports it again. Studio allows four candidate rounds, including failed builds and repairs. The optional serial draft precedes these rounds.

The author can add up to four named assembly close-ups to `source/camera.json` with `focal_views`. For example, `{"focal_views":[{"label":"Group head","target":[0,0.2,0],"width":0.12,"toward_camera":[1,0.4,1]}]}` frames a 12 cm region. Targets and view directions use glTF coordinates, with `toward_camera` pointing from the target to the viewer. The optional `up` direction defaults to +Y. Studio freezes these views on the first successful build. Each build saves the individual PNGs and sends a labeled `focal.png` sheet to the finishing, repair and review agents.

For an orthographic reference, the author can identify a shared landmark, scale and viewing direction in `registration.json`. Studio freezes that camera at the first successful build and gives the reviewer a side-by-side comparison at the reference's original framing in every round. Perspective photographs and style references can use the ordinary inspection views.

With `--style`, the reviewer compares construction and surface finish at the example's viewing scale. Blocking issues trigger another build. Optional polish notes stay in the review record and can accompany an accepted model.

On acceptance, open `model.glb` and `preview.png` in the requested directory. The `source/` folder holds the editable project and its rebuild instructions. The original brief and reference copies are in `inputs/`, and `rounds/` contains the renders and review decisions. If review runs out, `status.json` records the remaining issues and the last rendered candidate for inspection.

The [Il-76 benchmark](../benchmarks/il76/) includes a complete brief, a shape reference, a style reference and an automated rebuild check.

## Choose an agent

```sh
target/release/feta studio "Build a ceramic desk lamp" -o out/lamp --mode sketch --agent claude --model sonnet
target/release/feta team "Create a low table with four tapered legs" -o out/table --agent claude
```

Both commands accept `--agent codex` or `--agent claude`. Use `FETA_AGENT=claude` to set a default. An explicit flag takes priority. Set `FETA_CODEX` or `FETA_CLAUDE` to the executable path if the CLI is outside PATH. Omit `--model` for the provider's default. Studio records agent selection in its status and timing files.

Use a Claude Code version with `--restricted` support (tested with 2.1.347). Studio authors receive the scene schema and file tools in their job directory. Feta builds, measures and renders the scene. Other roles use text and image inputs without shell access. Research can enable web search. Claude images must be PNG, JPEG, GIF or WebP, at most 5 MiB each and 22 MiB combined per call. Team requests JSON from Claude without file tools.

### Connect a custom Studio worker

Pass `--agent-command /absolute/path/to/worker` in place of `--agent`. Feta starts that executable directly in the job directory and sends one JSON object on stdin. It includes `version` (1), `role`, `prompt`, `task`, `images` (local paths), `model` (optional name or null) and `access` (`read-only` or `workspace-write`). Follow the prompt and task for that role. Authors write the requested files, including `scene.json` and `REBUILD.md`. Surveyors, reviewers and judges return the requested JSON.

Write only the final answer to stdout as UTF-8, up to 1 MiB. Send diagnostics to stderr and exit nonzero on failure. Use a trusted executable. It inherits the environment and must enforce the requested access itself. Team has its own [worker contract](#build-with-an-agent-team).

## Model several assemblies in parallel

For a complex subject with distinct assemblies, add `--parallel 2`, `--parallel 3` or `--parallel 4` to native Studio. Each modeler uses a separate agent session. Allow for more simultaneous usage. A single small part or a model whose details all depend on one surface usually suits serial mode.

```sh
target/release/feta studio "Build a vintage touring bicycle with a lugged steel frame, spoked wheels, a leather saddle and canvas bags." --parallel 3 -o out/tourer
```

The surveyor specifies the jobs, attachment points, palette and weights in `team.json` alongside the frozen measurements. Each modeler builds **and finishes** one assembly in `source/components/<id>/`. The first also sets the cameras. Studio validates the scenes and merges them in plan order. Jobs can borrow unused capacity from each other. Invalid geometry, duplicate names and capacity conflicts go back to the affected jobs for up to three attempts per job. A failed job leaves diagnostics in `components/<id>/` and prevents a partial delivery.

The first assembled scene goes straight to the same measurements and independent visual review as a serial candidate. Repairs apply to the whole model. Edit or rebuild the accepted revision from **`source/scene.json`**. The separate component inputs may predate integration repairs.

To measure a run, use `elapsed_ms` in the accepted project's `status.json`. Each `*.timing.json` records one agent call with start and end offsets from the same clock. Times overlap, so adding them overstates the wait. The slowest job and any repairs determine how much time parallel modeling saves. Use a fresh output directory for each comparison. The legacy `--blender` option is incompatible with parallel mode.

## Build with an agent team

Build the current checkout using `cargo build --release --locked`. With Codex or Claude Code signed in and on your path, Feta can take a brief, ask a planner to agree on dimensions and interfaces, and launch up to four modeling agents at a time.

```sh
target/release/feta team "Create an articulated inspection lamp with a weighted base, a two-link arm, and a matching shade. Specify where each joint meets." -o out/inspection-lamp
```

Feta checks each component by building its mesh. If a modeler returns invalid geometry, it receives the error and its previous response and gets up to two attempts to correct it. Other jobs keep running. If a job still fails, the command exits with an error and reports a recovery directory containing the plan, accepted component files and a `status.json` listing each job's outcome.

A successful run writes the plan, one editable scene per job, `status.json`, a GLB and a preview to the requested directory. Jobs share one coordinate frame and their meshes appear in plan order. You also get a joined `scene.json` when it fits one regular Feta scene. After editing `jobs/<id>.json`, regenerate each output with the commands below.

```sh
target/release/feta assemble out/inspection-lamp -o out/inspection-lamp/model.glb
target/release/feta assemble out/inspection-lamp -o out/inspection-lamp/preview.png
```

To export the assembled geometry, choose a [model or drawing file](exports.md) such as `team.step`, `team.3mf` or `team.pdf` as the output of `assemble`. This also works for teams too large for one scene file.

Run a custom Team worker with `feta team "brief" -o NEW_DIR -- WORKER [ARG...]`. The project skills cover the worker contract, reference fitting and delivery checks.

- [Team builds and component handoffs](../.agents/skills/feta-team-build/SKILL.md)
- [Fit a model to a reference image](../.agents/skills/feta-reference-fit/SKILL.md)
- [Finish and verify the delivered GLB](../.agents/skills/feta-glb-delivery/SKILL.md)

For the measurement format and a small local example, see [Auditing a GLB](measurements.md).
