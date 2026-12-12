# Making a model with Feta

Start with the [first-model walkthrough](docs/first-model.md). Use the user's brief to author an original scene. Use meters, Y up and a stable name for each part.

- **Local shell** — Build this checkout with `cargo build --release --locked` and use `target/release/feta`. Consult `feta schema`. Save the editable JSON, run `feta preview scene.json -o preview.png`, inspect the image, and export with `feta build scene.json -o model.glb`. For translucent parts, render the exported GLB with `feta render model.glb -o views`. Use the full path to the executable when it is outside your PATH.
- **MCP** — Keep one `feta mcp` connection open. Use `load` or `put` to create geometry, `preview` to see it, and `edit` to revise it. Call `export` with `{"format":"glb"}` to receive the file in the tool response. Use `{"format":"json"}` for the editable scene. [Client-side file retrieval](docs/agent-interfaces.md#mcp)

Use **Packed** by default. Plain `feta build`, native Studio, team assembly and GLB exports from MCP and JSON Lines retain full surface detail with meshopt compression and quantized attributes. Keep the editable scene. For clients without extension support or for input to `optimize`, use `feta build scene.json --standard -o standard.glb` or `{"format":"glb","standard":true}`. Explicit Studio `--blender` projects use Standard. Only simplify or request smaller LODs when the task calls for them. Run [the motorcycle export benchmark](benchmarks/meridian-650/) to verify the approved Packed output from a fresh clone.

Hand the user the GLB, editable scene and preview from the same revision. In a remote host, decode the returned artifact bytes and attach them through the host's file interface.

For a finished multi-part model from a brief and images, use native `feta studio`. If assemblies can be modeled independently, use `feta studio "brief" --parallel 3 -o NEW_DIR` with 2–4 modelers. Each finishes its own assembly. Rebuild the accepted revision from `source/scene.json` to include any joint repairs. Review the surveyor’s evidence in `measurements.json`. The same plan applies to every round. Run `feta audit model.glb measurements.json` to repeat the measurement checks locally. Inspect the support sheet and visible connections as well as the full object.

For [automatic delivery budgets](docs/exports.md#export-automatically-against-two-budgets), run `feta lod source/scene.json --triangles 99999 --bytes 999999 --levels 2 --audit measurements.json -o NEW_DIR`. Replace the inclusive limits and number of levels with the requested targets. Keep the master unchanged and inspect every delivered level. Disclose visible losses, failed contacts and the required decoder.

For a [smaller model](docs/exports.md#make-a-smaller-glb) with manual control, use `feta simplify` on a copy of the editable scene for fewer triangles and `feta optimize` on a Standard GLB for cleanup. Add `--meshopt` to pack a second copy for compatible viewers. Report both triangle counts and byte sizes. Audit and inspect the delivery files, including any close-ups and part contacts.

## Edit an existing design

Keep a native scene and use [model history](docs/model-history.md) for variants. Start a branch per agent from one revision. Group named parts by function, record parent assemblies, and lock any geometry that must stay fixed. Use `feta show` and `feta diff` to review precisely what changed. Every `feta edit` batch needs the correct branch base revision. If it is stale, inspect the intervening changes before retrying. Export the accepted branch, render its GLB and repeat applicable measurements. Include the project directory or a snapshot when handing off semantic groups. In MCP and JSON Lines, use `history` with `action: "checkout"` to load a revision into the live session before exporting.

## Reusable modeling skills

For multi-component builds, use [feta-team-build](.agents/skills/feta-team-build/SKILL.md). For silhouette or likeness corrections against an image, use [feta-reference-fit](.agents/skills/feta-reference-fit/SKILL.md). For physically based materials, packaging and viewer verification, use [feta-glb-delivery](.agents/skills/feta-glb-delivery/SKILL.md).
