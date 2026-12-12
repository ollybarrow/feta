# Measure an exported model offline

Use `feta audit MODEL.glb PLAN.json` with Studio's saved plan or your own. Run this small example from the checkout.

```sh
mkdir -p out
target/release/feta build examples/cart.json -o out/cart.glb
target/release/feta audit out/cart.glb examples/cart-measurements.json
```

Move both rear rollers from Z = −0.40 to −0.25 m in a copy of [the dolly](../examples/cart.json) and rebuild. The count and floor checks still pass. The [plan](../examples/cart-measurements.json) catches the wrong rear station and a 0.15 m shortfall in wheelbase. The command writes a JSON report to stdout and exits nonzero for a failed check or invalid input. Reading the report costs no agent calls.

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
