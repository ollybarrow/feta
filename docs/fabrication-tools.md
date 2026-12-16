# Fabrication tools for agents

These [MCP and JSON Lines tools](agent-interfaces.md) leave the active scene unchanged and return its current `revision`. Supply `ifRevision` to reject stale requests. Each JSON line below is a request for `feta serve`. For MCP, call the named tool with the same `args` object.

## Check or repair a mesh

Start in a fresh session. This example checks a 0.5 mm thick shim against the default 0.8 mm minimum, then checks it against a 0.4 mm requirement.

```jsonl
{"op":"put","args":{"part":{"name":"shim","shape":{"type":"box","size":[0.015,0.0005,0.010]}}}}
{"op":"manufacture","args":{"ifRevision":1}}
{"op":"manufacture","args":{"ifRevision":1,"wallMm":0.4,"overhangDeg":45,"repair":true}}
```

Scene geometry uses metres and Y up. The [manufacturing screen](manufacturing.md) reports issues per part. Set a positive `wallMm` and an `overhangDeg` between 0 and 90 from vertical, inclusive. Wall thickness and overhangs are estimates.

`repair` defaults to false. With repair enabled, Feta applies conservative topology fixes to a copy and checks that copy again. Inspect `before`, `repair.changes`, the resulting `parts` and `pass`. Mesh repairs leave thin walls for the designer to address. To adopt a repair, pass the returned `scene` to `load` with the returned revision as `ifRevision`.

## Look up components and print settings

```jsonl
{"op":"component_catalog","args":{"kind":"electronics","query":"DIP_8"}}
{"op":"component_catalog","args":{"kind":"wiring","query":"socket"}}
{"op":"component_catalog","args":{"kind":"print","query":"resin"}}
```

Choose `electronics` for footprints and pads, `wiring` for connectors or `print` for presets and materials. Omit `query` to list every entry in that catalogue. The optional search matches any part of an entry name regardless of case. Use the resulting fields with `electronics`, `wiring` or `print`.

## Import board geometry

```jsonl
{"op":"import_kicad","args":{"text":"(kicad_pcb (general (thickness 1.6)) (gr_rect (start 20 15) (end 60 45) (layer Edge.Cuts)) (footprint Test:J (layer F.Cu) (at 30 25) (property Reference J1) (pad 1 smd rect (at 0 0) (size 1 2) (layers F.Cu))))"}}
```

Pass the UTF-8 contents of a supported [KiCad board](kicad.md) as `text`. The returned `plan` uses millimetres relative to the top left of its rectangular outline. Pass it to `electronics` to generate geometry and check design rules. Confirm inferred body dimensions before relying on clearances.

## Inspect a sliced print

```jsonl
{"op":"inspect_print","args":{"format":"gcode","dataBase64":"RzIxCkc5MApNODIKRzEgWDEgWTIgWjAuMiBGOTAwCkcxIFgxNSBFMQpHMSBaMC40CkcxIFgxMjAgRTIK","settings":{"bed_mm":[100,100,100]}}}
```

This example contains two layers and one move outside the configured bed. Pass standard Base64 file bytes in `dataBase64` and select `gcode`, `sl1` or `sl1s`. Optional `settings` use the [print profile](printing.md) fields. Inspection defaults to the standard FDM preset for G-code and the resin preset for SL1 archives. The inspector reads the file without executing printer commands or contacting a machine. Verify the job and machine settings in your slicer.

Each encoded request, including the JSON envelope, must fit within 8 MiB. For larger jobs, use `feta print inspect FILE` locally.
