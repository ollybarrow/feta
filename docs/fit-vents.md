# Vent a cover around fixed parts

> Give this cover at least 2,200 mm² of clear ventilation with 3 mm slots and at least 2 mm of web. Avoid the frame, posts and cable channel. Keep all other parts fixed.

The person can point to the cover and describe the change. The agent resolves the part, revision and scene digest, identifies the obstructions and finds `scene_fit_vents` by searching [MCP discovery](agent-toolkit.md) for “fit vents”. Feta tries both slot directions and keeps the original mounting holes.

## Propose and revise

For the original display below, the agent can request a proposal on the loaded scene without changing the session.

```json
{
  "name": "scene_fit_vents",
  "arguments": {
    "parts": ["Back"],
    "avoidParts": ["Frame", "Post 1", "Post 2", "Post 3", "Post 4", "Cable channel"],
    "minOpenAreaMm2": 2200,
    "slotWidthMm": 3,
    "minWebMm": 2,
    "ifRevision": 1
  }
}
```

- Choose one [profile extrusion](profile-extrusion.md) or a box with a unique thinnest dimension. The result is an editable profile extrusion. Dimensions in the request are in mm and mm². The returned `vents.slots` are native contours in local metres.
- `avoidParts` names up to 32 distinct other parts with at most 8,192 triangles in total. Feta projects their full meshes along the panel normal regardless of depth. A hollow frame can leave its centre usable. Omitted parts do not block slots. Include only parts that must leave a clear path, even when locking the entire assembly.
- `minOpenAreaMm2` counts the new slots alone. Give a positive target, a width of 0.2–100 mm and a web of 0.1–100 mm. The web applies between slots and to panel edges, existing holes and named obstructions. Optional `maxSlotLengthMm` limits overall length, including the rounded ends. It defaults to 16 times the width and must be at least twice the width.

For a [model recipe](model-recipes.md), lock every other part with `lockParts`. Use the same arguments in one step with `op` set to `scene_fit_vents`. Put `ifRevision` on the enclosing [transaction](guarded-edits.md). Preview with `dryRun`, then commit the reviewed change at the same revision. Check that only the cover changed.

Keep the uncut assembly and recipe. Replay after the cable channel moves. For an in-place refit on an already cut cover, pass the previous `vents.slots` unchanged as `previousSlots`. Feta removes that exact trailing sequence before fitting the new bank. If the contours no longer match, it refuses the change. Without this argument all existing holes stay in place.

## What passes

Feta starts with a centre row or centre web, splits runs around obstructions and adds rows until the slots meet the target. It prefers fewer slots and shortens them to reduce excess area. A profile can have up to 256 holes and 8,192 sampled points in total, with at most 128 new slots per call. This bounded search can miss a viable off-centre or angled pattern.

The fitter measures the decrease in panel face area, checks the through path along each slot centreline and reserves two profile tolerances in the web calculation. It repeats these checks after reopening a Packed GLB of the panel and named obstructions. Inspect `packedOpenAreaMm2`, `packedWebLowerBoundMm` and `packedOpenRadiusMm` in the `vents` report. The radius allows for chords at the ends. Clear area is geometric. Airflow, temperature, strength and manufacturing tolerances need separate checks.

## Reproduce the comparison

The [Claude 3D Builds example](https://claude.com/resources/articles/claude-3d-builds) from 21 December 2026 shows ventilated rear housings on a wall display. The following results use Feta's own display and speaker. The reference shows no measured open area. The round ends follow the overall-length convention in [CadQuery 2.8.0](https://github.com/CadQuery/cadquery/blob/v2.8.0/cadquery/cq.py#L1738-L1769). For overall length `L` and width `D`, the nominal slot is a [round buffer](https://shapely.readthedocs.io/en/stable/reference/shapely.buffer.html) of radius `D/2` around a segment of length `L − D`.

The [headless MCP example](../examples/agents/fit_vents.py) opens a fresh session per case and binds the brief to a selected part. It uses a fixed agent plan for these requests. An MCP agent interprets other requests. Developers can reproduce the check from the repository root with fresh output directories.

```sh
cargo build --locked
python3 -B examples/agents/fit_vents.py target/debug/feta --control -o target/vents-before
python3 -B examples/agents/fit_vents.py target/debug/feta -o target/vents-after
```

| Cover and obstruction | Uniform rows, clear mm² | Fitted, clear mm² | New slots | Locked parts |
| --- | ---: | ---: | ---: | ---: |
| 188 × 82 mm display, 18 mm channel | 1,952.2 | 2,201.1 | 20 | 17 |
| Same recipe, 26 mm channel moved 43 mm | 1,760.2 | 2,201.1 | 24 | 17 |
| 132 mm round speaker grille, 20 mm brace | 1,904.2 | 2,201.1 | 18 | 2 |

The control copies eight 100 × 3 mm slots at 6 mm pitch from `profile_vent`. Each pattern opens 2,384.2 mm² before obstructions. The [independent checks](../examples/agents/vent_cases.py) subtract the rectangle blocked by the channel or brace in each slot. They check the fitted slots against the drawing and compare the volume removed divided by the 3 mm panel thickness with the fitted area.

All three fitted covers remained closed solids with zero blocked slot area and a Packed web lower bound of 2.002 mm. Reopening the complete GLBs gave zero locked-part bounds drift and at most 0.0068 mm error across 2,912 slot and mounting-hole wall samples against a 0.025 mm limit. Each output directory includes the seed, bound request, plan, revised scene, GLB, checks and report.
