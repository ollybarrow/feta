# Fit cross-lap joints

> Move this divider 32 mm to the right and recut its mating slots. Keep the same fit. Leave everything else fixed.

Moving the middle divider alone hits both shelves. Each shelf needs its old slot closed and a new one 32 mm farther right. In the Alder bookcase the two central openings change from 292 mm each to 324 and 260 mm. The outer openings stay 272.6 mm wide.

## Fit and refit

Use [MCP discovery](agent-interfaces.md#mcp) with “cross lap”. The agent can put this step into a [model recipe](model-recipes.md) for the loaded bookcase.

```json
{
  "op": "scene_fit_cross_laps",
  "args": {
    "parts": ["Lower shelf", "Upper shelf"],
    "fromParts": ["West", "Middle", "East"],
    "clearanceMm": 0.2,
    "minWebMm": 8,
    "move": {"part": "Middle", "byMm": 32}
  }
}
```

* **Initial fit.** Omit `move`. Start with two perpendicular groups of axis-aligned boxes. Each board must have a unique shortest dimension (its thickness) and cross every board in the other group. Select 1–12 distinct names per group, up to 36 crossings. Use [dados](fit-dados.md) for shelves ending inside side panels.
* **Insertion direction.** Feta infers the shared depth axis. Slots in `parts` open at its positive end and slots in `fromParts` at its negative end. Both groups get editable profile extrusions. Swap the groups at initial fit to reverse insertion. For Alder, support the shelves with slots facing forward. Slide the dividers in from the front until their front edges sit 12 mm behind the shelf edges.
* **Fit allowance.** The gap at **each** cheek and between slot ends is `clearanceMm` (0.01–10 mm). An 18 mm divider needs an 18.4 mm slot here. Slot ends meet around the midpoint of the **shared** depth. A 300 mm shelf and a 282 mm inset divider get depths of 153.1 and 141.1 mm respectively. Positive `minWebMm` (default 1) guards the material beside and behind cuts and the engagement of both boards.
* **Revision.** Reuse the same groups and clearance on the fitted scene. The signed shift follows the selected member's thickness axis. Feta checks the existing profiles before replacing them. Missing mates, custom cuts and insufficient webs cause rejection. Bounds checks also reject a shifted board or restored material entering another part outside the grid. This conservative test can reject a move into a hollow part. Keep the seed for stock or layout changes.

A direct call returns a proposal. For a [guarded edit](guarded-edits.md), bind the pick to the source and revision, lock all parts except the selected board and its crossing mates, and check interference. Preview the recipe in a transaction with `dryRun: true`. Confirm `changedParts` and replay against the same `ifRevision`. Require `committed: true`. Inspect `crossLaps` on the recipe step for two entries per joint, including opening face, dimensions, sample points and measured native and Packed gaps.

## Reproduce the two jobs

The [compact MCP client](../examples/agents/fit_cross_laps.py) uses [two fixed briefs and drawings](../examples/agents/cross_lap_cases.py). An agent interprets the request and chooses the groups, named target and displacement. The example tests that handoff with a picked point, part name, scene digest and revision. It does not parse arbitrary text.

```sh
python3 examples/agents/fit_cross_laps.py target/debug/feta --control -o /tmp/redrawn
python3 examples/agents/fit_cross_laps.py target/debug/feta -o /tmp/fitted
```

The control recreates every affected profile with `extrude_profile`, reserving 0.002 mm extra per cut edge for floating-point rounding. Both paths use the same drawing checks. Step sizes below count compact JSON bytes in the recipe's `steps` array.

| Job | Redrawn steps / bytes | Fitted steps / bytes | Points on reopened GLB |
| --- | ---: | ---: | ---: |
| Bookcase, six crossings | 5 / 1,795 | 1 / 146 | 972 |
| Move middle divider | 3 / 1,138 | 1 / 181 | 974 |
| Drawer, four crossings | 4 / 1,258 | 1 / 151 | 648 |
| Move right divider | 3 / 944 | 1 / 193 | 650 |

A translation alone produced two clashes in each revision. Both complete recipes passed the 0.05 mm drawing tolerance with minimum gaps within 0.20–0.25 mm and zero measured drift on locked parts. The drawer uses four stock thicknesses and accepts dividers from above. The savings are in describing the cuts. Both clients still make 22 calls per bookcase stage and 20 per drawer stage, excluding initial load and final sheets.

Inspect the reports and removal plans alongside each seed, recipe and export. The [sheet check](../examples/agents/cross_lap_sheets.py) reads the final DXF contours back against the drawing, with 0.005 mm tolerance. [Cut sheets](panel-cut-sheet.md) use one thickness per sheet, a 5 mm margin and 3 mm spacing. These are nominal outlines. Measure actual stock, allow for tool width and corner radius, and test a joint on offcuts. Already cut shelves need replacement for this revision. Plan fixings, strength and anti-tip protection separately.

The 48 × 28 inch low bookcase extends a suggested prompt in [Claude 3D Builds](https://claude.com/resources/articles/claude-3d-builds) (21 December 2026). The extra dividers and measurements are Feta's own test. [Boxes.py TrayInsert](https://github.com/florianfesti/boxes/blob/b437271f600fda7590102f0224b1d4b9eefcf1d6/boxes/generators/trayinsert.py#L116-L123) shows the opposed-slot technique, and [BurnTest](https://github.com/florianfesti/boxes/blob/b437271f600fda7590102f0224b1d4b9eefcf1d6/boxes/generators/burntest.py#L25-L34) describes process calibration.
