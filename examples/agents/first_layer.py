"""Prepare curved Caldera vanes and a Lumen sun visor over compact Feta MCP."""

import argparse
from hashlib import sha256
import json
from pathlib import Path
from zipfile import BadZipFile, ZipFile

import calibrate
from extend_part import bind_viewer
from fascia.vanes import VANES
from first_layer_checks import verify
from fit_keyholes import server
from print_plates import TOOL, client, deliver
from surface import pretty, read_object, record_calls

LAYER = dict(heightMm=.2, minAreaMm2=20, minMarginMm=.2)


def selection(call, source, rev, case):
    # Replay the agent's interpretation of two fixed requests on the solid models.
    if case == "display":
        names, what = ["Sun visor"], "just this visor"
    else:
        names, what = VANES, "this intake vane and the other seven"
    intent = (f"Prepare {what} for my 340 × 320 × 200 mm printer with a 0.2 mm first layer. "
              "Keep everything at full scale and leave the design unchanged.")
    scene = json.loads(source)
    parts = {p["name"]: p for p in scene["parts"]}
    shape = parts[names[0]]["shape"]
    grid = shape["sections"] if shape["type"] == "section_loft" else shape["surface"]["grid"]
    pick = grid[len(grid) // 2][len(grid[0]) // 2]
    brief = dict(scene=scene["name"], part=names[0], targets=names, instruction=intent,
                 pointSource="pickedSurface", pointM=pick, lockParts=list(parts))
    request = bind_viewer(call, brief, rev)
    if (request["sourceSha256"] != sha256(source).hexdigest() or request["revision"] != rev
            or any(request[k] != v for k, v in brief.items())):
        raise ValueError("Unexpected selection, source scene or revision")
    return request


def control(call, args):
    # First try the same set. Check each vane separately to distinguish a
    # missing build face from a packing failure on a crowded bed.
    names = args["parts"]
    groups = [names] if len(names) == 1 else [names, *([n] for n in names)]
    for group in groups:
        try:
            call(TOOL, dict(args, parts=group))
        except RuntimeError as error:
            if "no flat bed contact" not in str(error):
                raise
        else:
            raise ValueError("Principal axes now work, revisit the control")
    return dict(plates=0, placedParts=0, noFlatContact=names)


def run(send, folder, output, baseline, feta=None):
    call, calls = record_calls(send)
    ranked = call("discover_tools", dict(query="orient curved parts for printing", limit=4))["ranked"]
    fields = call("discover_tools", dict(name=TOOL))["tool"]["inputSchema"]["properties"]
    source = read_object(folder / "scene.json")
    rev = call("load", dict(scene=source, ifRevision=0))["revision"]
    before = calibrate.export(call, rev)
    if before["glb"] != (folder / "model.glb").read_bytes():
        raise ValueError("The source scene and reviewed GLB disagree")
    request = selection(call, before["json"], rev, folder.name)
    args = dict(parts=request["targets"], bedMm=[340, 320, 200], marginMm=5, gapMm=5,
                ifRevision=request["revision"])
    if not baseline:
        args["firstLayer"] = LAYER
        if not LAYER.keys() <= fields["firstLayer"]["properties"].keys():
            raise ValueError("First layer limits missing from print_plates schema")
    if TOOL not in ranked or not args.keys() <= fields.keys():
        raise ValueError("Plate operation or arguments missing from discovery")
    output.mkdir()
    if baseline:
        summary = control(call, args)
    else:
        plates = deliver(call, args, output)
        with ZipFile(output / "plate-set.zip") as package:
            manifest = package.read("manifest.json")
        if json.loads(manifest)["scale"] != 1:
            raise ValueError("Expected full-scale delivery")
        selected = [p for p in source["parts"] if p["name"] in request["targets"]]
        if all(p["shape"]["type"] == "section_loft" for p in selected):
            # A two-sided fit goes directly to the bed. Export an independent
            # unplaced 3MF for comparison without changing the live assembly.
            group = call("scene_extract", dict(parts=request["targets"], name="Solids", ifRevision=rev))
            with server(feta) as inspection:
                isolated, extra = record_calls(client(inspection))
                loaded = isolated("load", dict(scene=group["scene"], ifRevision=0))
                reference = isolated("export", dict(format="3mf", ifRevision=loaded["revision"]))
                calls.extend(extra)
            (output / "solids.3mf").write_bytes(reference)
        else:
            reference = (folder / "panels.3mf").read_bytes()
        summary = verify(plates, args, reference)
        (output / "manifest.json").write_bytes(manifest)
    if calibrate.export(call, rev) != before:
        raise ValueError("Plate preparation changed the scene or GLB")
    summary.update(parts=len(request["targets"]), lockedParts=len(request["lockParts"]),
                   lockedDriftMm=0, totalToolCalls=len(calls), plateCalls=calls.count(TOOL))
    report = dict(summary, calls=calls, discovery=ranked, glbSha256=sha256(before["glb"]).hexdigest())
    for filename, data in [("request", request), ("print", args), ("report", report)]:
        (output / f"{filename}.json").write_text(pretty(data), encoding="utf-8")
    return summary


def main():
    parser = argparse.ArgumentParser(description=__doc__, allow_abbrev=False)
    parser.add_argument("feta")
    parser.add_argument("source", type=Path, help="Output directory of thicken.py or solid_sections.py")
    parser.add_argument("--case", choices=["caldera", "display", "both"], default="both")
    parser.add_argument("--control", action="store_true", help="Require flat contact on a principal face")
    parser.add_argument("-o", "--output", type=Path, required=True)
    args = parser.parse_args()
    try:
        args.output.mkdir(parents=True)
        cases = ("caldera", "display") if args.case == "both" else (args.case,)
        results = {}
        for case in cases:
            with server(args.feta) as child:
                results[case] = run(client(child), args.source / case, args.output / case, args.control, args.feta)
        print(pretty(results), end="")
    except (RuntimeError, OSError, ValueError, TypeError, KeyError, IndexError, BadZipFile) as error:
        parser.error(str(error))


if __name__ == "__main__":
    main()
