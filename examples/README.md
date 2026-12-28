# Examples

Run the commands below from the repository root with [Feta built from source](../docs/first-model.md#build-the-current-cli). Use an empty output directory for each render.

```sh
mkdir -p out
target/release/feta build examples/submarine.json -o out/submarine.glb
target/release/feta render out/submarine.glb -o out/submarine-views
```

| Scene | What to try |
| --- | --- |
| [Roller cart](cart.json) | Check ground contact and wheel alignment with the [measurement plan](cart-measurements.json). |
| [Harbour light](guide/) | Draw a [printable assembly guide](../docs/assembly-guide.md) for a stacking lighthouse. |
| [Survey submarine](submarine.json) | Edit a named part in a small 38-part model. |
| [Engine nacelle](nacelle.json) | Render a close-up using the [camera file](nacelle-camera.json). |
| [The Sidereal Wayfarer](tortoise-observatory.json) | Inspect a detailed 471-part composition. |
| [Meridian 650](../benchmarks/meridian-650/) | Rebuild a touring bike or [replay its scrambler conversion](../benchmarks/meridian-650/scrambler/). |
| [Heritage](../benchmarks/meridian-650/heritage/) | Render the green scrambler in 4K or animate its exploded view. |
| [Camera iris](iris/) | Open and close fourteen leaves with one dial. |
| [Materials](../docs/materials.md) | Inspect six finishes under the same light. |
| [Mechanical assemblies](../docs/mechanics.md) | Infer gears, a belt drive or a suspension rig. |
| [Feed slide](../docs/motion.md) | Catch a collision and repair the stroke. |
| [Pulley](../docs/reverse.md) | Recover an editable pattern from triangles. |
| [Il-76 cargo aircraft](../benchmarks/il76/) | Run Studio with shape and style references. This benchmark requires a signed-in Codex CLI. |

## Made with Feta

![Feta preview of a giant tortoise carrying an observatory and astronomer](tortoise-observatory.png)

An agent built [The Sidereal Wayfarer](tortoise-observatory.json) from an empty scene using the following prompt. It used native previews to refine the model. The result has 471 named parts and 72,296 triangles.

> A giant tortoise carries a working astronomer’s observatory on its back. Give it a distinctive silhouette, a telescope aimed at the stars, and a way for the astronomer to climb aboard. Make the animal and the architecture feel like they belong together.

The smaller [survey submarine](submarine.json) has 38 editable parts. You can also see a [Blender render of its exported GLB](submarine.jpg).
