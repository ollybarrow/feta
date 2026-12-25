# Manufacturing and production tools

The `production` group covers process estimates, scene edits and drawing packages. All seven tools accept `ifRevision`. Use [`print_plates`](print-plates.md) to receive a ZIP of full-scale 3MF plates directly in the response. All calculations run locally. Only `prepare_production` can create a file, and only when given a new ZIP path. None of the tools sends commands to a machine.

These examples use JSON Lines. Start `feta serve` or use the same arguments with [MCP](agent-interfaces.md#mcp). With `feta mcp --discover`, pass the operation name and arguments to `call_tool`. To get a runnable example for any operation, request `discover_tools` with its name and read `tool.inputSchema.examples[0]`.

## Edit and recheck a panel

This example stages a 2.5 mm plate, adjusts it to 2 mm stock, checks the target dimensions, then packages four copies. The native scene uses metres, XZ for the blank and Y for thickness. Process inputs, reported dimensions and drawings use millimetres.

```jsonl
{"op":"load","args":{"ifRevision":0,"scene":{"version":1,"name":"Panel","parts":[{"name":"plate","shape":{"type":"box","size":[0.08,0.0025,0.04]}}]}}}
{"op":"optimise_for_manufacturing","args":{"process":"laser","stockThicknessMm":2,"maxChangeMm":0.5,"maxBlankMm":[100,3,60],"ifRevision":1}}
```

The first screen flags `stock_thickness`. Inspect the proposed `scene`, `changes` and `reports` before accepting the edit. The original bottom face stays fixed, so the new Y centre is −0.25 mm. The proposal leaves revision 1 active. To accept this example, load the returned scene as follows.

```jsonl
{"op":"load","args":{"ifRevision":1,"scene":{"version":1,"name":"Panel","parts":[{"name":"plate","shape":{"type":"box","center":[0,-0.00025,0],"size":[0.08,0.002,0.04]}}]}}}
{"op":"prepare_production","args":{"process":"laser","stockThicknessMm":2,"maxBlankMm":[100,3,60],"quantity":4,"material":"Aluminium","densityGcm3":2.7,"pricePerKg":4,"ifRevision":2}}
```

The predicted net mass is 17.28 g per plate and 69.12 g for the batch. Use `path` to save the ZIP in a shared directory, or decode the inline `dataBase64` value. MCP exposes the ZIP in a resource block. An existing destination causes an error and stays untouched.

Both high-level calls also accept an explicit `scene`. Omit it to inspect the session. The process defaults to `fdm` and `minWallMm` defaults to 0.8. For thinner stock, choose a compatible minimum explicitly. Use `maxBlankMm` to constrain each part's world-axis XYZ envelope.

### What the screen measures

Every process checks mesh closure, winding and sampled thickness. A missing thickness measurement is a failure. A pass covers only the reported checks, and a person still needs to approve the setup. Use the [inspection tools](spatial-tools.md) to verify contacts and the [tolerance tools](tolerance.md) to check critical fits.

| Process | Additional conditions |
| --- | --- |
| `fdm` | Downward faces over `overhangDeg` from vertical, default 45°, above the common build plane. Check supports with your slicer. |
| `cnc` | Surface normals facing away from a +Y approach above the lower datum. Verify actual tool and fixture access separately. |
| `sheet_metal`, `laser` | Flat prismatic blanks in XZ. Optional `stockThicknessMm` checks the Y span within 0.001 mm. Use a developed blank for bent parts. |
| `injection_moulding` | Single +Y pull, minimum-Y parting plane and local normal check for reverse faces or draft below `minDraftDeg`, default 1°. Confirm mould release and parting geometry. |

`optimise_for_manufacturing` edits native boxes, preserves the lower Y datum, and centres changes in X and Z. It raises undersized spans to the required minimum, matches sheet gauge and adds linear mould draft through editable section lofts. Other shapes are checked and left for manual editing. Supply exact names in `lockedParts` to preserve selected boxes. The default maximum change in a span is 2 mm, controlled by `maxChangeMm`.

The tool skips proposed edits whose new bounding boxes overlap another part. That conservative check may block a valid edit in a hollow assembly. The batch reverts if the number of issues fails to decrease or a new issue appears. Inspect `blocked` and rerun the analysis after manual changes.

### Review package

`prepare_production` checks the supplied geometry as authored. Read `status` and `pass` even when a ZIP was produced. A `needs_review` archive captures a failed screen for diagnosis. Geometry that an encoder cannot represent produces an error. The archive includes these files.

| Files | Contents |
| --- | --- |
| `manifest.json`, `checks.json` | Process, limitations, per-part evidence, issues and inventory |
| `scene.json`, `model.glb` | Editable scene and Packed GLB |
| `assembly.pdf`, `assembly.svg`, `parts/001.svg` and subsequent indices | Dimensioned orthographic sheets. The numbered sheets follow the BOM. |
| `bom.csv`, `bom.json` | One row per named part. Physical stock, `densityGcm3` and `pricePerKg` apply to the whole assembly. The stock label is independent of the visual finish. |
| `model.3mf` or `faceted.step` | Z-up 3MF for FDM, otherwise a faceted STEP exchange file. Use [precision CAD](cad-tools.md) to preserve analytic curves. |
| `parts/001.dxf` and subsequent indices | For sheet and laser only. A 1:1 top projection for each part, without kerf offsets. Verify closed contours before CAM. |

`quantity` is the assembly count. Mass and cost use the net mesh volume, excluding waste, labour, tooling and overhead. Unknown density or unverified solid volume leaves the relevant totals unset. Price requires density. Use one currency throughout.

Packages support 100,000 triangles and 64 MiB before compression. The inline ZIP limit is 6 MiB. For a larger archive, provide a fresh `.zip` path in an existing directory.

## Process calculations

These four operations use only the values supplied to them. Measure the actual part before transferring dimensions. Numeric ranges and required inputs appear in the tool schemas.

### Milling a rounded pocket

```jsonl
{"op":"cnc_milling","args":{"lengthMm":60,"widthMm":40,"depthMm":8,"cornerRadiusMm":6,"toolDiameterMm":10,"fluteLengthMm":22,"flutes":3,"stepDownMm":2,"stepOverMm":4,"chipLoadMm":0.04,"surfaceSpeedMMin":150,"maxRpm":12000,"maxFeedMmMin":2500}}
```

Requested RPM is 1,000 × surface speed / (π × diameter). RPM is capped by the supplied limit. Feed is RPM × flutes × chip load. The removed volume accounts for all four rounded corners. Ideal cutting time divides that volume by feed × stepover × average pass depth, excluding entry, repositioning, acceleration and finishing. Check spindle power, deflection, holder clearance and workholding separately.

### Developing a two-bend bracket

```jsonl
{"op":"sheet_metal_bend","args":{"flangesMm":[20,80,20],"bendsDeg":[90,-90],"widthMm":50,"thicknessMm":2,"insideRadiusMm":3,"kFactor":0.4}}
```

Supply one more virtual-sharp outside length than signed bend angle. Angles are changes in direction. For magnitude θ in radians, allowance is θ × (inside radius + K × thickness) and setback is (inside radius + thickness) × tan(θ / 2). The tool subtracts both adjacent setbacks and adds each bend allowance. The example produces a 111.938 mm developed length. Bend centres are measured from the first blank end along +X. The returned `scene` is a flat blank. Overlapping setbacks suppress the blank and identify the short flanges with one-based indices. Validate springback and bend limits with the actual tooling.

### Nesting laser-cut plates

```jsonl
{"op":"laser_cut_plan","args":{"lengthMm":80,"widthMm":40,"sheetLengthMm":300,"sheetWidthMm":200,"holesMm":[[10,20,5],[70,20,5]],"kerfMm":0.2,"gapMm":1,"marginMm":2,"copies":6,"speedMmS":25,"pierceS":0.4}}
```

For different panels already in the assembly, use [`panel_cut_sheet`](panel-cut-sheet.md) to recover all through cuts on a single nominal DXF.

Hole inputs are [X, Y, diameter] in the sheet plane, measured from the finished lower-left corner. The two candidate grids use 0° and 90° orientations. The larger capacity wins. Add each `originsMm` offset to the returned `localPath` coordinates, which already incorporate rotation. The circle triples use **radius** in the output. The outer path is offset outwards by half the kerf, and holes are offset inwards. Leave a full kerf at the sheet margin and two between finished parts. This estimate excludes common-line cutting, travel, lead-ins and acceleration.

### Checking clamp capacity and shrinkage

```jsonl
{"op":"injection_moulding","args":{"partSizeMm":[80,20,50],"shrinkPercent":1.5,"cavities":2,"partProjectedAreaMm2":4000,"runnerAreaMm2":250,"pressureMPa":35,"safetyFactor":1.15,"availableClampKN":450,"draftDeg":1.5,"minDraftDeg":1,"wallMm":2,"flowLengthMm":90,"maxFlowRatio":120}}
```

The uniform shrink model scales XYZ by 1 / (1 − fractional shrink). Supply the cooled projected XZ area of **one** part and total runner area at mould size. Required clamp force uses cavity pressure in MPa × total projected mould area in mm² × safety factor / 1,000 to give kN. This example needs about 342 kN. Use measured material limits for the flow-length ratio and draft. Confirm fill, cooling and shrink anisotropy with process-specific analysis.
