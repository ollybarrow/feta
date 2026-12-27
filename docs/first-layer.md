# Orient curved parts for a print bed

> Prepare just this visor for my 340 × 320 × 200 mm printer with a 0.2 mm first layer. Keep everything at full scale and leave the design unchanged.

A curved rim can meet the bed along a line. To judge the material available for extrusion, an agent can ask [`print_plates`](print-plates.md) to measure a section halfway through the first layer. Feta searches for a build direction and packs the selected solids. It leaves the assembly editable in its original pose.

## Agent workflow

Search [MCP discovery](agent-interfaces.md#mcp) for `orient curved parts`. Bind the pick to the source digest, part name and scene revision. For the Lumen visor on a freshly loaded scene, the agent passes these arguments to `print_plates`.

```json
{
  "ifRevision": 1,
  "parts": ["Sun visor"],
  "bedMm": [340, 320, 200],
  "marginMm": 5,
  "gapMm": 5,
  "firstLayer": {
    "heightMm": 0.2,
    "minAreaMm2": 20,
    "minMarginMm": 0.2
  }
}
```

Omit `firstLayer` to keep the default search for a flat contact patch along a principal axis. When opting in, supply all three fields.

- Match `heightMm` to the slicer's first layer. A 0.2 mm layer gives a cut at Z = 0.1 mm.
- Choose `minAreaMm2` for the total material in that cut. Holes and empty space between feet contribute no area.
- Choose `minMarginMm` for the smallest distance from the projected centre of mass to an edge of the cut's convex hull. The projection must be inside or on that hull. Feta assumes a solid of uniform density. Actual infill, wall paths and supports can move the centre of mass.

These example limits are screening criteria. They cannot establish bed adhesion. A narrow section may pass and still be too fine for a nozzle. Check each part's wall and overhang findings, first-layer toolpaths, support access and clearance for brims in the intended slicer. A model can pass placement with zero flat contact area.

## How Feta chooses and checks a pose

Feta tries the six principal directions and up to 256 directions from mesh face normals. It samples large faces and a spread of smaller faces. For overhangs beyond 45°, it ranks poses by projected area weighted by height above the first cut. This estimate can double-count overlapping projections and ignores material underneath. An [orientation study by Ding](https://doi.org/10.54254/2755-2721/2026.36407) discusses this approximation. [OrcaSlicer](https://github.com/OrcaSlicer/OrcaSlicer/blob/v2.5.4/src/libslic3r/Orient.cpp#L136-L166) also uses candidate normals in its orientation search.

If none of these directions works, Feta looks for a bed plane spanning several separate edges. It starts from the six principal directions, projects the uniform-density centre of mass towards the outer hull and tries the resulting plane normals. It refines each direction up to four times. The hull only suggests orientations. The actual material in the [first layer of each solid](solid-sections.md) must still meet both limits.

For each part, Feta keeps the first passing direction with a fitting footprint. It tests in-plane rotations along sampled edges of the projected convex hull, then allows quarter turns during packing. Sampling can miss a feasible pose. Failed limits or an incomplete plate set stop the whole request.

Open `manifest.json` in the returned ZIP. For each placement with `up: "custom"`, inspect `first_layer`.

- `area_mm2` and `margin_mm` are measured again on the reopened 3MF. Compare them to the requested limits. `contact_mm2` measures flat contact at the bed itself.
- `rotation` and `translation_mm` map source XYZ in millimetres to printer XYZ in millimetres, Z up. Multiply by the three rows and add the translation. The rotation already includes `turn_deg`. To recover a source point, subtract the translation and multiply by the transpose.

## Reproduce the comparison

[Claude 3D Builds](https://claude.com/resources/articles/claude-3d-builds) shows a wall-mounted LED display. Its [print workflow](https://support.claude.com/en/articles/19151300-get-started-with-claude-3d-builds) hands a 3MF to the slicer. This Feta test starts with original calibrated views, adds [walls to the fitted surfaces](thicken.md) and prepares the curved visor separately from the electronics. The second design has eight intake vanes.

The [headless client](../examples/agents/first_layer.py) replays an agent's decisions for two fixed requests. It needs a local build, Python 3.10 or newer and fresh output directories.

```sh
python3 -B examples/agents/fit_surface_views.py target/debug/feta -o out/skins
python3 -B examples/agents/thicken.py target/debug/feta out/skins -o out/solids
python3 -B examples/agents/first_layer.py target/debug/feta out/solids --control -o out/cardinal
python3 -B examples/agents/first_layer.py target/debug/feta out/solids -o out/tilted
```

| Selection | Default placed | With firstLayer | Plates | Least area | Least margin |
| --- | ---: | ---: | ---: | ---: | ---: |
| Lumen visor | 0/1 | 1/1 | 1 | 28.51 mm² | 0.284 mm |
| Caldera vanes | 0/8 | 8/8 | 2 | 602.18 mm² | 2.525 mm |

Each design took one plate call with the new option. The control also tried each vane alone to isolate the flat-contact failure. [Independent checks](../examples/agents/first_layer_checks.py) recovered all 18,800 triangles from the plates within 0.000020 mm of the model-space 3MF. The GLB and JSON stayed byte-identical. All nine parts triggered overhang warnings. Review supports and the thin visor edge before any physical print. See [local slicing and inspection](printing.md).

### Check the actual toolpaths

After extracting the Lumen ZIP, an agent can keep its orientation and run the [local slicer](printing.md) in a fresh directory. For the two Caldera plates, run each job separately with the same settings. Never send generic output directly to a printer.

```sh
target/debug/feta print slice plate-01.3mf --orientation keep --bed-mm 340x320x200 --layer-mm 0.2 --supports everywhere -o out/visor
target/debug/feta print inspect out/visor/plate.gcode --bed-mm 340x320x200
```

With PrusaSlicer 2.9.2, generic PLA, a 0.4 mm nozzle and no brim or raft, all three jobs had model and support paths on the first layer and zero out-of-bed moves. The visor had just one continuous 59.56 mm model path on that layer. The narrow base makes adhesion a particular concern. Check the slicer's full paths when the offline preview reports sampling. Physical adhesion and support removal remain untested.

A second pass on the same visor raised just `minMarginMm` to 1. The search found a broader base with a 351.42 mm² section and 6.104 mm margin. With the same support settings, estimated material rose from 11.94 to 18.23 g. Use the agent's placement report and the actual slice together when weighing stability against support cost.
