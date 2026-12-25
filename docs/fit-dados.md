# Fit shelf and divider joints

“Cut matching through dados in both sides for these shelves with 0.2 mm clearance on both cheeks and at the bottom. Keep the shelves and case fixed.”

A dado is a flat-bottomed groove across a panel. Here it runs from one edge to the other so a shelf can slide in from the front. An 18 mm shelf entering each side by 6 mm needs an 18.4 mm wide groove, 6.2 mm deep, for the requested gaps. Feta measures the shelf in place. The agent never needs to trace a polygon or ask for an axis.

## Fit from the approved parts

Search [MCP discovery](agent-interfaces.md#mcp) for “dado joints”. With the bookcase loaded at revision 1, this call proposes both panels and leaves the session untouched.

```json
{
  "name": "scene_fit_dados",
  "arguments": {
    "parts": ["Side L", "Side R"],
    "fromParts": ["Lower shelf", "Upper shelf"],
    "clearanceMm": 0.2,
    "minWebMm": 4,
    "ifRevision": 1
  }
}
```

- Use one or two parallel box panels and 1–12 parallel box inserts. Each box must have a unique shortest dimension. Panel and insert thickness directions must be perpendicular. Every insert must enter one broad face of **each** panel, stop inside it and overlap some of its length along the groove.
- The cut runs the full panel length even for a short insert. The groove intervals must be separate, including cuts on opposite faces. Use [blind pockets](fit-pockets.md) for enclosed seats or [openings](fit-opening.md) for components that pass through the panel thickness.
- `clearanceMm` (0.01–10 mm) applies separately to each side wall and the floor. `minWebMm` (positive, default 0.1 mm) protects the stock behind, between and beside the cuts. Feta sizes each wall to clear both the native insert and its decoded Packed copy, rounding outwards to float32 mesh positions. Allow margin for the strict stock check.

Use the arguments without `ifRevision` in one [recipe](model-recipes.md) step. Lock every other name with `lockParts`. Respect the request scope. A pick that locks the opposite side only permits work on the selected panel. Preview the recipe in a [transaction](guarded-edits.md) with `dryRun`, review the changed names and commit against the original revision. **Save the uncut source and the recipe.** The result uses editable [profile extrusions](profile-extrusion.md). After a shelf moves, replay on the revised box stock to regenerate both sides.

Read `dados` on the proposal or recipe step in panel order, then insert order. Each joint lists the outward `face`, groove `axis`, `lengthMm`, `widthMm`, `depthMm` and `remainingMm` behind the floor. Measure `startMm` from the panel's low edge along the insert thickness direction to the first cheek. For example, in the revised bookcase the lower groove starts 257.8 mm above the base of each side.

Feta checks that each cut panel is closed and oriented. The closest pair distances `nativeGapMm` and `packedGapMm` must fall between the requested gap and 0.05 mm above it. Reuse each joint's `check` with [measure_surface_error](surface-checks.md) to sample both cheeks and the floor after delivery. Check other parts and the [assembly path](disassembly.md) separately. Geometry checks cannot establish structural capacity, retention, tool access or tipping safety.

## Reproduce the revision

Anthropic's [21 December 2026 guide](https://claude.com/resources/articles/claude-3d-builds) suggests a 48 × 28 inch bookshelf with two shelves. It gives a prompt without measured results. This original example adds a sliding fit and a change of shelf height. It follows the practice of [sizing a dado from the mating shelf](https://www.woodworkersjournal.com/jig-based-joinery-techniques-perfect-dadoes-every-time/) and the linked cuts in [FreeCAD Woodworking 4.0](https://github.com/dprojects/Woodworking/blob/4.0/Docs/README.md#magiccutlinks).

The [headless MCP client](../examples/agents/fit_dados.py) replays agent decisions for [two briefs](../examples/agents/dado_cases.py). Each includes a surface point, a selected part, explicit permission to cut both panels, locks, a revision and a source digest. A connected agent interprets free text. The example simulates the selection and exercises the tool without a viewer.

Developers can run the controls on [15e6c95](https://github.com/ollybarrow/feta/commit/15e6c9521e7f3debf744537c0c3ea736bde64cdf) or the current binary. Use the current binary for the third run. Each command needs a fresh output directory.

```sh
python3 -B examples/agents/fit_dados.py feta --control -o out/original-profiles
python3 -B examples/agents/fit_dados.py feta --redraw -o out/redrawn-profiles
python3 -B examples/agents/fit_dados.py feta -o out/joints
```

The control fits the initial scenes with two literal `extrude_profile` steps, using 24 vertices for the bookcase and 32 for the rack. Replaying those coordinates after a move blocks both revised assemblies. Redrawing eight vertices across the two profiles restores each fit. An agent could also parameterize the profiles. The new step follows the actual named inserts without supplying any vertices or updating a position parameter.

Each comparison probes the reopened GLB at 5 × 13 locations on each of three faces per joint. The independent drawing tolerance is 0.05 mm. Errors below are maxima.

| Revision | Misses with old profiles | Old profiles | Redrawn profiles | Unchanged dado recipe |
| --- | ---: | ---: | ---: | ---: |
| Lower shelf raised 37 mm | 390 / 780 | 6.2 mm | 0.000016 mm | 0.000018 mm |
| Middle divider shifted 32 mm | 390 / 1170 | 5.2 mm | 0.000012 mm | 0.000012 mm |

On the revised bookcase even the redrawn profiles left a minimum gap of 0.199974 mm after export. The new recipe measured 0.200003 mm across all ten revised joints, clearing the strict 0.2 mm minimum. All 216 exported vertex positions on the five locked bookcase parts and four locked rack parts stayed identical. Both revised slide plans passed, requiring each insert to leave through the front before either support panel. The full workflows still used 22 MCP calls per bookcase and 24 per rack, including discovery, preview and verification.

In `out/joints/raised` and `out/joints/shifted`, read `dry-fit.md` for blank sizes, groove locations and trial assembly order. The two fixtures use pre-positioned parts and assume separate support throughout. They omit fasteners and stock allowances. To inspect the lower shelf in [Build it](disassembly.md), generate the offline viewer and open `out/bookcase/viewer.html`.

```sh
feta disassemble out/joints/raised/scene.json --plan out/joints/raised/rules.json -o out/bookcase
```
