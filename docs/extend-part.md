# Change a length from a fixed end

Point at a bolt and ask the agent, “Make this bolt 5 mm longer and keep the head fixed.” The agent can extend the shank while keeping the seat and head in place. The tip bevel travels with the tip. The [offline viewer](disassembly.md#present-and-edit-a-model) can capture the request and show a returned comparison. A connected agent interprets the words and decides the signed change. The offline page has no embedded agent.

## Agent workflow

1. Keep the exact source the user reviewed. Bind the selected name and instruction to the live revision. Protect every other part with [recipe locks](model-recipes.md). If the reference surface is ambiguous, ask what needs to stay put.
2. Discover `scene_extend` by name or search for “lengthen fastener”. For a preview call it with `{"parts":["Bolt 3"],"byMm":5,"ifRevision":1}`. It returns the candidate scene and leaves the session unchanged. Positive values lengthen and negative values shorten.
3. For a reversible change put the same operation in a `model_recipe`. Supply `ifRevision` on the outer `transaction`, run with `dryRun` first and require exactly the named part to change. Commit against the same revision after review. A stale plan must be reviewed again.
4. Check `extension` on the proposal or recipe step. Reopen the full exported GLB with [`verify_surfaces`](surface-checks.md) using `extension.check` and any independent references. Check interference separately before relying on fit.

| Native shape | What stays fixed | What changes |
| --- | --- | --- |
| Headed `lathe` | Head, seat, origin, axis and radii | Length of one straight cylindrical shank. The profile must run monotonically from pole to pole with one radial shoulder, a wider head and a flat or tapering tip. Either traversal order works. |
| `profile_extrusion` | Sketch plane, contours, through holes and sign | Magnitude of the extrusion distance |
| `box` | One outward face identified by the agent | Thickness normal to that face. Only boxes take and require `fixedFace`, e.g. `"+y"` holds the top. |

The operation rejects other shapes, collapsed lengths and changes too small to resolve. It preserves topology and accepts up to 16,384 source vertices. It checks each native vertex against its expected fixed or shifted position, then measures each expected point against the decoded Packed part. It checks both projected ends and the span, including drift between the old and new Packed parts. The error limit is 0.05 mm. The change in span must also be within half the requested delta.

Read `beforeMm` and `afterMm` for native spans, `packedBeforeMm` and `packedAfterMm` for decoded spans, and `fixedEndDriftMm` for the absolute projected shift. The compact replay check includes both ends and up to 31 other samples. These are sampled geometry checks. They cannot certify clearance, threads, strength or manufacturing tolerances.

## Reproduce the two requests

This developer example runs local MCP clients. The two 5 mm decisions below are the agent's interpretation of the fixture instructions. The user only supplies intent and an optional selection.

```sh
cargo build --locked
feta="$PWD/target/debug/feta"
python3 examples/agents/fastener.py "$feta" -o inputs
for part in led rail; do
  python3 examples/agents/extend_part.py "$feta" "inputs/$part/scene.json" \
    "inputs/$part/request.json" --by-mm 5 -o "revised-$part"
done
python3 examples/agents/fastener.py "$feta" --verify revised-led/model.glb revised-rail/model.glb
python3 -B tests/modelling_tools/extend_agent.py "$feta"
```

The [fixture generator](../examples/agents/fastener.py) builds a 160 mm display and uses the [index rail](../examples/disassembly/rail.json). To repeat on the calibrated case, add `--display PATH` to both generator calls with the same [calibrated display scene](../examples/agents/calibrate.py). The verification points come from the independent design dimensions.

The [agent example](../examples/agents/extend_part.py) uses an isolated session. It checks a digest of the canonical source in addition to the session-local revision. The example generates viewer comparisons for up to 120 parts. For a fresh **Change** request from a surface pick, the host can supply `--from-viewer` with the matching saved scene and request. This checks the pin on both native and Packed surfaces before binding the snapshot. A pin alone cannot establish scene identity. Never pair an unversioned pick with an arbitrary newer scene. The host must keep the original alongside it.

Open `review.html` for the assembly or `detail.html` for the selected part alone. Both compare the two native scenes with the same surface targets. The folder also contains the revision-bound request, editable scene, recipe, checks, measured report and checked GLB.

## Benchmark

Anthropic's [21 December 2026 example](https://claude.com/resources/articles/claude-3d-builds) shows an LED enclosure. Its [Change workflow](https://support.claude.com/en/articles/19151300-get-started-with-claude-3d-builds) describes pointing and asking for a revision. We used an original enclosure and added a fixed-head constraint. The comparison below uses Feta [4cea0eb](https://github.com/ollybarrow/feta/commit/4cea0eb3aca34f0c75cfccdb4d0c5948159864f6) as the control. We did not run Claude. The distinction between [offsetting selected faces](https://cad.onshape.com/FsDoc/library.html#opOffsetFace-Context-Id-map) and scaling informed the fixed-end design.

Peak distance in mm from independent target points to the changed part in each reopened GLB, using the 187.4 mm calibrated display and the rail.

| Revision | Centre resize | Resize then translate | Native extension |
| --- | ---: | ---: | ---: |
| Bolt 3, 15 → 20 mm | 2.5000 | 0.9990 | 0.0069 |
| Stop, 16 → 21 mm | 2.5000 | 0.0212 | 0.0133 |

For the controls, resize to XYZ spans of 8 × 8 × 20 mm and 20 × 34 × 21 mm respectively. The second control adds a Z translation of −2.5 mm and +2.5 mm respectively. Translation restores the outer end but leaves the bolt head stretched. Both controls convert the two profiles to meshes. The single extension step preserves both profiles. All 1,706 assembly samples passed at 0.05 mm and all 22 other parts retained their decoded vertex positions.
