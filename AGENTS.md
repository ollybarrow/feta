# Making a model with Feta

Start with the [first-model walkthrough](README.md#make-your-first-model-from-a-prompt). Use the user's brief to author an original scene. Use meters, Y up and a stable name for each part.

- **Local shell** — Build with `cargo build --release --locked` or use the release executable. Consult `feta schema`. Save the editable JSON, run `feta preview scene.json -o preview.png`, inspect the image, and export with `feta build scene.json -o model.glb`. Use the full path to the executable when it is outside your PATH.
- **MCP** — Keep one `feta mcp` connection open. Use `load` or `put` to create geometry, `preview` to see it, and `edit` to revise it. Call `export` with `{"format":"glb"}` to receive the file in the tool response. Use `{"format":"json"}` for the editable scene. [Client-side file retrieval](README.md#mcp)

Hand the user the GLB, editable scene and preview from the same revision. In a remote host, decode the returned artifact bytes and attach them through the host's file interface.

## Reusable modeling skills

For multi-component builds, use [feta-team-build](.agents/skills/feta-team-build/SKILL.md). For silhouette or likeness corrections against an image, use [feta-reference-fit](.agents/skills/feta-reference-fit/SKILL.md). For physically based materials, packaging and viewer verification, use [feta-glb-delivery](.agents/skills/feta-glb-delivery/SKILL.md).
