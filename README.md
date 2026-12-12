# Feta Cheese 3D

**Build in 3D at the speed of thought.**

Feta is a local 3D modeler for AI agents. Your agent interprets the prompt and authors a scene with named, editable parts. Feta generates the geometry, renders a PNG on the CPU, and exports a colored GLB. One Rust executable provides a CLI, a persistent JSON Lines session and an MCP stdio server.

**Packed is the default GLB export.** A normal build keeps the authored detail and compresses the file. Try the [Meridian 650 motorcycle](benchmarks/meridian-650/). From a clean checkout, run `sh benchmarks/meridian-650/run.sh` to reproduce the reviewed 581,366-triangle GLB and verify the result without a model service.

Try the [Il-76 cargo aircraft benchmark](benchmarks/il76/) to run a full agent team from the original brief and two images. From a clone with Rust, Python 3 and a signed-in Codex CLI, run `sh benchmarks/il76/run.sh`. It uses public specification search and verifies the resulting GLB against the editable source.

## Make your first model from a prompt

Give a coding agent this brief:

> Use Feta to make a two-color desk lamp from scratch. Give it a teal base, a brass gooseneck and a flared teal shade. Check a preview, then give me the editable scene JSON, the PNG and the GLB.

From a shell with Git and Rust 1.88 or later, clone the repo and build Feta:

```sh
git clone https://github.com/ollybarrow/feta.git
cd feta
cargo build --release --locked
FETA="$PWD/target/release/feta"
```

Build this checkout for Packed exports and the current Studio commands. Older releases, including v0.1.0, predate them. To use a published version, download and extract the appropriate archive. On macOS and Linux, set `FETA` to the extracted program's absolute path, such as `FETA="$PWD/feta"` in the extraction directory. On Windows, the program is `feta.exe`. The shell examples below use POSIX syntax.

[Linux x86-64](https://github.com/ollybarrow/feta/releases/latest/download/feta-linux-x86_64.tar.gz) · [macOS Apple Silicon](https://github.com/ollybarrow/feta/releases/latest/download/feta-macos-arm64.tar.gz) · [macOS Intel](https://github.com/ollybarrow/feta/releases/latest/download/feta-macos-x86_64.tar.gz) · [Windows x86-64](https://github.com/ollybarrow/feta/releases/latest/download/feta-windows-x86_64.zip) · [SHA-256 checksums](https://github.com/ollybarrow/feta/releases/latest/download/SHA256SUMS)

Here is a complete scene an agent can write for that brief. Run this block to make the files yourself, or use the same workflow with an original design. Coordinates are in meters, with Y pointing up.

```sh
mkdir -p out/first-model
cat > out/first-model/lamp.json <<'JSON'
{
  "version": 1, "name": "Gooseneck lamp", "parts": [
    {"name":"base","color":"#146B6C","shape":{"type":"ellipsoid","center":[0,0.02,0],"radii":[0.11,0.02,0.085]}},
    {"name":"switch","color":"#E4B76D","shape":{"type":"ellipsoid","center":[0.04,0.037,0.035],"radii":[0.012,0.006,0.012]}},
    {"name":"neck","color":"#E4B76D","shape":{"type":"loft","rings":[
      {"center":[-0.04,0.03,0],"radius":[0.009,0.009]},
      {"center":[-0.04,0.26,0],"radius":[0.009,0.009]},
      {"center":[-0.02,0.31,0],"radius":[0.009,0.009]},
      {"center":[0.025,0.33,0],"radius":[0.009,0.009]},
      {"center":[0.075,0.31,0],"radius":[0.009,0.009]},
      {"center":[0.09,0.27,0],"radius":[0.009,0.009]}
    ]}},
    {"name":"shade","color":"#146B6C","shape":{"type":"loft","segments":32,"rings":[
      {"center":[0.09,0.275,0],"radius":[0.018,0.018]},
      {"center":[0.09,0.25,0],"radius":[0.027,0.027]},
      {"center":[0.09,0.19,0],"radius":[0.065,0.065]}
    ]}}
  ]
}
JSON
"$FETA" inspect out/first-model/lamp.json
"$FETA" preview out/first-model/lamp.json -o out/first-model/lamp.png
"$FETA" build out/first-model/lamp.json -o out/first-model/lamp.glb
```

Open `out/first-model/lamp.png` to see the shape. To widen the shade, increase the two radii on its last ring, then rerun the preview and build commands. Give the user `lamp.glb` for a 3D viewer, `lamp.json` for further edits, and `lamp.png` for a quick look.

## Build with an agent team

Build the current checkout using `cargo build --release --locked`. With a signed-in Codex CLI on your path, Feta can take a brief, ask a planner to agree on dimensions and interfaces, and launch up to four modeling agents at a time.

```sh
target/release/feta team "Create an articulated inspection lamp with a weighted base, a two-link arm, and a matching shade. Specify where each joint meets." -o out/inspection-lamp
```

Feta checks each component by building its mesh. If a modeler returns invalid geometry, it receives the error and its previous response and gets up to two attempts to correct it. Other jobs keep running. If a job still fails, the command exits with an error and reports a recovery directory containing the plan, accepted component files and a `status.json` listing each job's outcome.

A successful run writes the plan, one editable scene per job, `status.json`, a GLB and a preview to the requested directory. Jobs share one coordinate frame and their meshes appear in plan order. You also get a joined `scene.json` when it fits one regular Feta scene. After editing `jobs/<id>.json`, regenerate each output locally:

```sh
target/release/feta assemble out/inspection-lamp -o out/inspection-lamp/model.glb
target/release/feta assemble out/inspection-lamp -o out/inspection-lamp/preview.png
```

A custom agent executable can replace Codex with `feta team "brief" -o NEW_DIR -- WORKER [ARG...]`. The project skills cover the worker contract, reference fitting and delivery checks.

- [Team builds and component handoffs](.agents/skills/feta-team-build/SKILL.md)
- [Fit a model to a reference image](.agents/skills/feta-reference-fit/SKILL.md)
- [Finish and verify the delivered GLB](.agents/skills/feta-glb-delivery/SKILL.md)

## Build a finished model from one prompt

`feta studio` gives an independent surveyor, the artists and a visual reviewer the same brief and references. By default one agent builds a draft and another finishes it. It requires a signed-in Codex CLI. The agents write an editable Feta scene, and Feta's Rust engine builds and inspects the exported GLB. Studio makes multiple agent calls per command.

```sh
cargo build --release --locked
target/release/feta studio "Build a glazed ceramic espresso machine in cream and forest green. Match the silhouette in the photo. Include the controls, group head, drip tray and maker's wordmark." --reference machine.png -o out/espresso
```

Supply another `--reference IMAGE` for a second view of the subject. Use `--style IMAGE` for a rendered example of the desired material treatment, graphic style and level of detail. The artists and reviewer receive it separately from the shape references. For example, a photo can define the shape while a scale model sets the standard for its finish. Choose a new output directory for each run. Use native Studio for dimensional checks and automatic support views. The optional `--blender PATH` retains the older visual-only review workflow and still builds geometry with Feta.

Before a native build, the surveyor works in a separate read-only session without the draft or shell access. It proposes a common frame, part names, dimensions, tolerances and a basis for each decision. Studio checks the plan, retries once on invalid input, and freezes it in `measurements.json` outside the modeling workspace. The artists receive this plan. Source edits cannot relax the checks.

Search is disabled by default. For a publicly documented product, `--research` enables web search for the surveyor alone. This instructs it to search public make and model specifications, cite sources and label estimates. Queries may leave the machine. Omit this option for private subjects. Check the plan’s sources and assumptions before relying on a dimension.

Studio compiles the canonical `source/scene.json` for every round and saves a frozen copy alongside that round’s GLB. It renders the exported GLB from the front, side and three-quarter view, with a separate detail close-up. Feta measures each draft and finished candidate, saves `rounds/<round>/audit.json`, and adds an underside and attachment sheet in `views/supports.png` for ground-contact groups. In serial mode the finisher receives draft failures. Candidate measurement failures go directly to a repair agent with the measured error, target, images and any open visual issues. A candidate must pass the frozen checks to reach visual review. A reviewer sees the current renders and references. If it finds a material visual problem, a modeling agent receives the images and feedback, edits the project and exports it again. Studio allows four candidate rounds, including failed builds and repairs. The optional serial draft precedes these rounds.

The author can add up to four named assembly close-ups to `source/camera.json` with `focal_views`. For example, `{"focal_views":[{"label":"Group head","target":[0,0.2,0],"width":0.12,"toward_camera":[1,0.4,1]}]}` frames a 12 cm region. Targets and view directions use glTF coordinates, with `toward_camera` pointing from the target to the viewer. The optional `up` direction defaults to +Y. Studio freezes these views on the first successful build. Each build saves the individual PNGs and sends a labeled `focal.png` sheet to the finishing, repair and review agents.

For an orthographic reference, the author can identify a shared landmark, scale and viewing direction in `registration.json`. Studio freezes that camera at the first successful build and gives the reviewer a side-by-side comparison at the reference's original framing in every round. Perspective photographs and style references can use the ordinary inspection views.

With `--style`, the reviewer compares construction and surface finish at the example's viewing scale. Blocking issues trigger another build. Optional polish notes stay in the review record and can accompany an accepted model.

On acceptance, open `model.glb` and `preview.png` in the requested directory. The `source/` folder holds the editable project and its rebuild instructions. The original brief and reference copies are in `inputs/`, and `rounds/` contains the renders and review decisions. If review runs out, `status.json` records the remaining issues and the last rendered candidate for inspection.

### Model several assemblies in parallel

For a complex subject with distinct assemblies, add `--parallel 2`, `--parallel 3` or `--parallel 4` to native Studio. Each modeler uses a separate signed-in Codex session. Allow for more simultaneous usage. A single small part or a model whose details all depend on one surface usually suits serial mode.

```sh
target/release/feta studio "Build a vintage touring bicycle with a lugged steel frame, spoked wheels, a leather saddle and canvas bags." --parallel 3 -o out/tourer
```

The surveyor specifies the jobs, attachment points, palette and weights in `team.json` alongside the frozen measurements. Each modeler builds **and finishes** one assembly in `source/components/<id>/`. The first also sets the cameras. Studio validates the scenes and merges them in plan order. Jobs can borrow unused capacity from each other. Invalid geometry, duplicate names and capacity conflicts go back to the affected jobs for up to three attempts per job. A failed job leaves diagnostics in `components/<id>/` and prevents a partial delivery.

The first assembled scene goes straight to the same measurements and independent visual review as a serial candidate. Repairs apply to the whole model. Edit or rebuild the accepted revision from **`source/scene.json`**. The separate component inputs may predate integration repairs.

To measure a run, use `elapsed_ms` in the accepted project's `status.json`. Each `*.timing.json` records one agent call with start and end offsets from the same clock. Times overlap, so adding them overstates the wait. The slowest job and any repairs determine how much time parallel modeling saves. Use a fresh output directory for each comparison. The legacy `--blender` option is incompatible with parallel mode.

### Measure an exported model offline

Use `feta audit MODEL.glb PLAN.json` with Studio's saved plan or your own. Run this small example from the checkout.

```sh
target/release/feta build examples/cart.json -o cart.glb
target/release/feta audit cart.glb examples/cart-measurements.json
```

Move both rear rollers from Z = −0.40 to −0.25 m in a copy of [the dolly](examples/cart.json) and rebuild. The count and floor checks still pass. The [plan](examples/cart-measurements.json) catches the wrong rear station and a 0.15 m shortfall in wheelbase. The command writes a JSON report to stdout and exits nonzero for a failed check or invalid input. Reading the report costs no agent calls.

A plan has a nonempty `frame` and 1–128 checks within 64 KiB. Every check has a unique `label`, a case-sensitive `parts` selector, a `metric`, a numeric `target`, an absolute `tolerance` and a `basis` describing the evidence or assumption. Select an exact name, `prefix*`, `*suffix`, `*contains*` or `*` for all nodes. A missing selection fails. Except for counts, supply `axis` as `x`, `y` or `z` in world metres.

| Metric | What Feta checks |
| --- | --- |
| `count` | Number of selected mesh nodes, with integer target and zero tolerance |
| `span` | Full outside extent of the selected group |
| `center_span` | Distance along the chosen axis between the two extreme bounding-box centers |
| `min`, `max`, `size`, `center` | Lower bound, upper bound, full extent or midpoint for each selected part |

With `*` alone, `min`, `max`, `size` and `center` measure the entire model as one bounding box and require a scalar. For example, `max` on Y measures the highest point on the object. Use a named group such as `wheel.*` to test individual supports.

Per-part checks also accept a sorted list of targets with one entry per expected item. A scalar is tested on every item. Use a common prefix for supports with `min` on Y targeting zero. Studio frames their connections automatically and checks for coincident support bounds. Use a separate prefix for each row and check both axes within it. Sorting X and Z independently across a whole model loses which positions belong together.

The Rust inspector reads indexed triangle positions in the active scene, including node transforms. It ignores unused vertices and degenerate triangles. Checks measure world-aligned bounds. A single mesh containing many repeated shapes still counts as one node. Model one visible primary mesh per measured item, with separate names for its trim. The visual review remains essential for shape, orientation, contact quality and attachments. A passing plan can still contain a mistaken estimate.

## Choose an export format

| Use | Command |
| --- | --- |
| Packed, the native default | `feta build scene.json -o model.glb` |
| Standard, for core glTF 2.0 viewers | `feta build scene.json --standard -o standard.glb` |
| Editable source | `feta build scene.json -o copy.json` |

Packed keeps the original surface sampling and all named nodes. It repacks PNGs without reducing pixel precision, reuses identical streams, combines equivalent material definitions, removes unused UVs and cleans redundant geometry. Quantized attributes can change the surface slightly. The GLB requires `EXT_meshopt_compression` and typically `KHR_mesh_quantization`. Inspect the delivered file using `feta render` and `feta audit`. Use Standard for the original float attributes, viewers lacking those extensions and tools that need uncompressed input.

Native Studio, team assembly, MCP and JSON Lines use the same Packed path. Studio's explicit `--blender` mode writes Standard so the external renderer can inspect the actual deliverable. In Rust, `feta::glb::encode` and `feta::glb::packed` use Packed. Choose `feta::glb::standard` for the core encoder. GLB file summaries count the written geometry after cleanup. Inspecting the editable scene reports the source counts.

## Make a smaller GLB

Use the current checkout's release build. These commands run locally in Rust without Blender, Node or an agent service. Keep your original scene and full-resolution GLB.

### Export automatically against two budgets

For example, to ship an existing Studio model under 100,000 triangles and 1,000,000 bytes per file, run this from its project folder with Feta on your PATH.

```sh
feta lod source/scene.json --triangles 99999 --bytes 999999 \
  --levels 2 --audit measurements.json -o levels
feta render levels/lod0.glb --camera camera.json -o lod0-views
```

- Both limits are **inclusive**. Feta counts triangles after cleanup and measures the whole GLB, including embedded textures and metadata. The output directory must be new. Use the default single level if you only need one asset.
- `--levels 1..4` builds separate files from the original scene. Each additional level targets at most 85% of the previous file's triangle count. The application chooses which GLB to load.
- The exporter adjusts sampling along construction curves and regular surface grids. It then rebuilds triangle meshes with quadric-error edge contractions that check seams, face direction, UV orientation and part extrema. This produces static triangles and does not generate animation-ready quad loops.
- Feta transfers high-resolution surface normals to up to four eligible opaque parts. It requires matching, unambiguous UVs, retains existing normal maps and checks that the filtered bake reduces sampled normal error. Use `--bake-size 16..256` for the square map width in pixels (64 by default) or `0` to disable baking.
- Compact packing reuses identical attribute streams, quantizes geometry and tries lossless PNG repacking first. If needed, it can approximate RGB colours in larger base-colour and metallic-roughness maps. Image dimensions, alpha values and normal-map pixels are preserved. Check `reduced_palette` in `manifest.json`.
- Feta reopens each GLB, verifies the named nodes and optionally runs the original `--audit` plan. The manifest records attempts, sampling targets, final counts, texture bytes, baked parts and audit paths. If no compliant set is found in the bounded search, it reports an error before publishing. Try fewer levels or a larger budget.
- Inspect the saved GLBs from the same cameras. Thin fittings can lose contact, lettering can move and curves can show facets even after a passing audit. The chord target only controls local sampling. Viewers must support the reported glTF extensions, usually `EXT_meshopt_compression` and `KHR_mesh_quantization`.

### Control each stage separately

```sh
FETA="$PWD/target/release/feta"
mkdir -p out
"$FETA" simplify examples/cart.json --chord-mm 1 -o out/light.json
"$FETA" build out/light.json --standard -o out/raw.glb
"$FETA" optimize out/raw.glb -o out/clean.glb
"$FETA" optimize out/raw.glb --meshopt -o out/packed.glb
"$FETA" audit out/packed.glb examples/cart-measurements.json
"$FETA" render out/packed.glb -o out/packed-views
```

- **Fewer triangles** — `simplify` resamples curves, section lofts and eligible rectangular mesh patches in an editable scene. It leaves arbitrary triangle soups alone. `--chord-mm` is a local sampling target in millimeters. Larger values trade detail for fewer triangles. Check silhouettes and joins because this setting cannot bound total surface deviation. Repeat `--keep NAME` to leave selected parts unchanged.
- **Mesh cleanup** — `optimize` works on an existing static GLB. It welds identical vertex records within a primitive, discards unused vertices and zero-area triangles, merges identical material definitions and repacks the buffers. It preserves named parts, UV seams, hard normals and opposite faces. Blended layers retain order and multiplicity. Other primitives also get duplicate-face removal and vertex-cache optimization. This does not fill holes, repair disconnected parts or guarantee a watertight mesh.
- **Smaller downloads** — Add `--meshopt` for a delivery copy with quantized attributes and compressed geometry. This mode discards unreferenced UV channels and keeps embedded image bytes. Use `--keep-positions NAME` for full-precision coordinates on a named mesh or node that would otherwise be quantized. Repeat the flag for additional parts. Viewers need `EXT_meshopt_compression` and usually `KHR_mesh_quantization`. Keep the standard GLB for other viewers. Small or texture-heavy models may see little benefit.

For full detail, use the default `build` directly. Only run `optimize` on a Standard or other uncompressed input. To change packing options, rebuild from the editable scene with `--standard` first. Use a core glTF 2.0 GLB with static triangles and embedded buffer-view images. Skins, animations, morph targets, sparse accessors and extension-bearing input are unsupported. Feta can render and audit its own packed output. Its reader handles the meshopt stream modes and strides Feta emits, including unfiltered vertex and triangle streams. It does not implement every third-party meshopt filter.

The codec and vertex-cache optimizer use [meshopt-rs](https://github.com/yzsolt/meshopt-rs), a Rust port of [meshoptimizer](https://github.com/zeux/meshoptimizer). See the [license notices](THIRD_PARTY.md).

## Made with Feta

![Feta preview of a giant tortoise carrying an observatory and astronomer](examples/tortoise-observatory.png)

An agent built [The Sidereal Wayfarer](examples/tortoise-observatory.json) from an empty scene using the following prompt. It used native previews to refine the model. The result has 471 named parts and 72,296 triangles.

> A giant tortoise carries a working astronomer’s observatory on its back. Give it a distinctive silhouette, a telescope aimed at the stars, and a way for the astronomer to climb aboard. Make the animal and the architecture feel like they belong together.

The smaller [survey submarine](examples/submarine.json) has 38 editable parts. You can also see a [Blender render of its exported GLB](examples/submarine.jpg).

## Model format

Coordinates are right-handed, Y up, in meters. Each part has a stable name, an optional sRGB hex color and one shape. Box sizes are full lengths. Ellipsoid radii are measured along X, Y and Z. A loft sweeps elliptical rings along a 3D path and closes both ends. Its two radii follow the moving cross-section frame. The first width axis is projected from world X, falling back to world Z when parallel to the tangent. The frame travels along the path and each ring can add twist in degrees. Circular sampling defaults to 16 segments.

```json
{"version":1,"name":"Marker","parts":[
  {"name":"body","color":"#007F89","shape":{"type":"loft","segments":12,"rings":[
    {"center":[0,0,0],"radius":[0.3,0.3]},
    {"center":[0,1,0],"radius":[0.3,0.3]},
    {"center":[0.15,1.4,0],"radius":[0.08,0.08]}
  ]}}
]}
```

Models may contain 512 named parts and one million vertices in total. Lofts accept 2–1,024 rings with positive radii. Normals, closed ends, sRGB-to-linear conversion, indices and GLB materials are generated automatically. Parts are separate mesh nodes and can intersect. Fabrication tolerances, mesh booleans and rigging are outside the scope of v0.1.

### Detailed native parts

- `section_loft` joins corresponding perimeter vertices at successive stations. Use real cross-sections for airfoils and asymmetric shells. `cap_start` and `cap_end` default to true.
- `lathe` revolves `[axial_station, radius]` pairs around an arbitrary axis. Run the profile along the exterior in the axis direction, then back along the inside for a hollow shell. Use `closed:true` to close that profile.
- `radial_pattern` repeats a child shape around an axis. Use `origin`, `axis` and `count` to place spokes, turbine blades or bolt rings.
- `mesh` accepts indexed triangles and optional normals, linear RGBA vertex colors and UV coordinates. Feta calculates normals when the input omits them.
- An optional part `material` controls `metallic`, `roughness`, `opacity` and `double_sided`. Base-color, normal and metallic-roughness textures are self-contained base64 PNGs. Textured meshes use UVs, and Feta exports tangents for normal maps. Use `alpha_mode:"mask"` with optional `alpha_cutoff` for cutout artwork or `alpha_mode:"blend"` for translucent artwork.

For surface details, `feta project SCENE.json PLAN.json -o POINTS.json` projects planar `points` onto a named `part`. In the plan provide perpendicular world-space `right` and `up` directions, with their cross product pointing toward the visible side. The optional `origin` sets the projection origin and `offset` pushes hits toward the camera. The output preserves the input order and uses `null` for a ray that misses. Use the projected points in a native mesh to fit glazing, seams or livery to the built surface.

```sh
target/release/feta build examples/nacelle.json -o nacelle.glb
target/release/feta render nacelle.glb -o nacelle-views --camera examples/nacelle-camera.json
```

`feta render` reopens the exported GLB for material-aware views. Pass `--camera CAMERA.json` to declare front and up directions and a close-up. Use the lightweight `feta preview` to check basic form straight from the scene.

## Agent interfaces

### MCP

In MCP and JSON Lines, `{"format":"glb"}` returns Packed bytes. Request `{"format":"glb","standard":true}` for the uncompressed copy. The same option works with a server-side GLB path. Omit it for JSON exports.

Launch `feta mcp` as a stdio server through your MCP host. Substitute the absolute path of the built or extracted executable.

```json
{"mcpServers":{"feta":{"command":"/absolute/path/to/feta","args":["mcp"]}}}
```

Each connection starts with an empty scene. Keep it open while you model. Call `schema` to discover the scene format. Use `put` for one named part or `load` for a complete scene object. `edit` applies a sparse JSON merge patch, `remove` deletes a part, and `inspect` returns measurements. `preview` returns an MCP image block for iso, front, side and top views at 64–768 pixels.

**Return the file to the caller.** Call `export` with `{"format":"glb"}` in the same session. The tool returns an embedded MCP resource with MIME type `model/gltf-binary` and the complete file bytes encoded as base64. An MCP host can decode the blob and attach the file using its own download or artifact interface. Use `{"format":"json"}` to return the editable source too. The client and server can have separate filesystems.

In a Node.js host with a connected MCP SDK `client` and a scene already loaded:

```js
import { writeFile } from "node:fs/promises";

const result = await client.callTool({ name: "export", arguments: { format: "glb" } });
if (result.isError) throw new Error(JSON.stringify(result.content));
const file = result.content.find(item => item.type === "resource" && item.resource.mimeType === "model/gltf-binary");
if (!file?.resource.blob) throw new Error("Missing GLB resource");
await writeFile("lamp.glb", Buffer.from(file.resource.blob, "base64"));
```

**Write to a shared filesystem.** Call `export` with `{"path":"lamp.glb"}` to write on the server and receive the path and byte count. Relative paths resolve from the server's working directory. Supply exactly one of `format` and `path`.

### JSON Lines

Run `feta serve` for one persistent modeling session. Send one request per line. This sequence creates a part, revises it and returns the GLB bytes:

```jsonl
{"id":1,"op":"put","args":{"part":{"name":"dome","color":"#F3AF42","shape":{"type":"ellipsoid","radii":[1,0.5,1]}}}}
{"id":2,"op":"edit","args":{"name":"dome","changes":{"shape":{"radii":[1,0.7,1]}},"ifRevision":1}}
{"id":3,"op":"inspect","args":{"name":"dome"}}
{"id":4,"op":"export","args":{"format":"glb","ifRevision":2}}
```

Check `ok` on each response. Decode `result.dataBase64` from the final response to recover the GLB in the caller. A rejected change preserves the most recent successful revision. An optional `ifRevision` rejects stale changes with a `revision_conflict` code. Edits rebuild only the affected part. A color-only edit reuses all geometry. GLB export serializes the cached meshes. In JSON Lines, decode `result.pngBase64` from a `preview` response to save the PNG on the client.

## Verification

Run `cargo test --all-targets --locked` for geometry, rendering, file encoding and agent protocol tests. Reproduce the latency measurements with the Rust benchmark client.

```sh
cargo build --release --locked
cargo run --release --locked --example benchmark -- target/release/feta
```

These historical timings predate Packed exports. The following measurements are from the Rust prototype on an Apple M5 Max, using the 38-part, 4,636-triangle submarine. That macOS arm64 Rust 1.100.1 build was 862,976 bytes and the earlier Go build was 3,053,234 bytes. Both columns use the same Rust benchmark client. Timings include the local round trip. Fresh processes used warm filesystem caches. Model inference time is outside these measurements.

| Operation | Samples | Go median | Rust median | Rust p95 |
| --- | ---: | ---: | ---: | ---: |
| Start a process, build the scene and write its GLB | 50 | 4.16 ms | 2.43 ms | 3.70 ms |
| Resize one named part in a live session | 500 | 0.050 ms | 0.036 ms | 0.043 ms |
| Write the entire GLB from cached meshes | 100 | 0.284 ms | 0.234 ms | 0.434 ms |
| Render and return a 384 × 384 isometric PNG | 50 | 5.69 ms | 2.36 ms | 2.49 ms |

Existing Formtwig scene JSON works with Feta. The GLB generator identifier is `Feta`.

[MIT license](LICENSE)
