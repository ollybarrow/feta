"""Replay a revision-bound request to fit one oversized panel onto a desktop printer."""

import argparse
from hashlib import sha256
import json
from pathlib import Path
from zipfile import BadZipFile

import calibrate
from extend_part import bind_viewer
from fit_keyholes import server
from intake import bounds
import print_plates
import split_cases as cases
from surface import measure_parts, pretty, read_object, record_calls

TOOL = "scene_split_panel"
BED = [180, 130, 60]


def plan(call, request, ranked, saved):
    fields = call("discover_tools", dict(name=TOOL))["tool"]["inputSchema"]["properties"]
    args = dict(parts=[request["part"]], bedMm=BED, marginMm=5, keyDepthMm=8,
                clearanceMm=.25, minWebMm=3)
    if TOOL not in ranked or not args.keys() <= fields.keys():
        raise ValueError("Missing split tool or schema")
    recipe = dict(steps=[dict(op=TOOL, args=args)], lockParts=sorted(request["lockParts"]))
    if saved is not None and recipe != saved:
        raise ValueError("Moved ports must accept the same recipe")
    return saved or recipe


def commit(call, recipe, rev, panel):
    names = [panel.name, panel.name+" 2"]
    if not panel.side:
        names.append(panel.name+" 3")
    job = dict(steps=[dict(op="model_recipe", args=recipe)], ifRevision=rev)
    preview = call("transaction", dict(job, dryRun=True))
    if not preview["pass"] or preview["committed"] or sorted(preview["changedParts"]) != sorted(names):
        raise ValueError("Invalid preview or edit scope")
    result = call("transaction", job)
    if (not result["committed"] or result["revision"] != rev+1
            or result["changedParts"] != preview["changedParts"]
            or result["recipes"] != preview["recipes"]):
        raise ValueError("Commit differs from preview")
    report = result["recipes"][0]["steps"][0]["split"]
    seams = report["seams"]
    if (report["sections"] != names or report["axis"] != ("y" if panel.side else "x")
            or len(seams) != len(names)-1
            or any(not .25 <= s[key] <= .30 for s in seams for key in ("nativeGapMm", "packedGapMm"))):
        raise ValueError("Unexpected section count, orientation or clearance")
    return report


def verify(call, original, after, panel, locked, rev, names, cuts, key):
    geometry = call("inspect_geometry", dict(parts=names, ifRevision=rev))["parts"]
    if (sorted(p["part"] for p in geometry) != sorted(names)
            or any(not p["watertight"] or p["volumeM3"] <= 0
                   or p["topology"]["components"] != 1 for p in geometry)):
        raise ValueError("Expected closed individual solids")

    def parts(snapshot):
        return {p["name"]: p for p in json.loads(snapshot["json"])["parts"]}

    old, new = parts(original), parts(after)
    if set(new) != set(locked + names) or any(old[n] != new[n] for n in locked):
        raise ValueError("Changed approved part or unexpected membership")
    target = old[panel.name]
    for n in names:
        for field in ("material", "color"):
            if new[n].get(field) != target.get(field):
                raise ValueError("Finish changed on a split section")
    holes = [hole for n in names for hole in new[n]["shape"].get("holes", [])]
    if sorted(map(pretty, holes)) != sorted(map(pretty, target["shape"]["holes"])):
        raise ValueError("A bore definition changed")
    before = bounds(call, original["glb"], old)
    delivered = bounds(call, after["glb"], new)
    drift = max(abs(v-delivered[k])*1000 for k, v in before.items() if k[0] in locked)
    if drift:
        raise ValueError("Locked GLB bounds changed")
    for edge, extreme in [("min", min), ("max", max)]:
        for axis in "xyz":
            limit = extreme(delivered[n, edge, axis] for n in names)
            if abs(limit-before[panel.name, edge, axis])*1000 > .025:
                raise ValueError("Assembled span changed")
    checks = panel.checks(names, cuts, key)
    walls = measure_parts(call, after["glb"], checks, grouped=True)
    if not all(w["pass"] for w in walls):
        raise ValueError("Export misses a bore, seam or outside edge")
    summary = dict(lockedParts=len(locked), lockedDriftMm=drift, bores=len(panel.holes),
                   samples=sum(w["pointCount"] for w in walls),
                   peakMm=max(w["delivered"]["maxErrorMm"] for w in walls))
    if cuts:
        web = cases.minimum_web(panel, cuts, key)
        if web < 3:
            raise ValueError("A seam encroaches on a hole's required web")
        summary["minDrawingWebMm"] = web
    return summary, checks, walls


def run(send, name, output, control, saved, pick):
    output.mkdir()
    call, calls = record_calls(send)
    ranked = call("discover_tools", dict(query="split oversized panel for printing", limit=5))["ranked"]
    panel = cases.sensor() if name == "sensor" else cases.display(call, name == "revised")
    rev = call("load", dict(scene=panel.scene, ifRevision=0))["revision"]
    original = calibrate.export(call, rev)
    brief = panel.brief()
    request = bind_viewer(call, read_object(pick) if pick else brief, rev)
    if (any(request[k] != v for k, v in brief.items() if k != "pointM")
            or request["sourceSha256"] != sha256(original["json"]).hexdigest()):
        raise ValueError("Wrong selection, instruction or source snapshot")
    files = {"seed.json": original["json"], "seed.glb": original["glb"], "request.json": request}
    recipe, report, cuts, names = None, None, [], [panel.name]
    if not control:
        recipe = plan(call, request, ranked, saved)
        proposal = call(TOOL, dict(recipe["steps"][0]["args"], ifRevision=rev)) if name == "display" else None
        report = commit(call, recipe, request["revision"], panel)
        if proposal is not None and proposal["split"] != report:
            raise ValueError("Standalone and recipe split reports differ")
        rev += 1
        cuts = [s["positionMm"] for s in report["seams"]]
        names = report["sections"]
        files["recipe.json"] = recipe
    after = calibrate.export(call, rev)
    key = report["keyOffsetMm"] if report else None
    summary, checks, walls = verify(call, original, after, panel, request["lockParts"], rev, names, cuts, key)
    args = dict(parts=names, bedMm=BED, marginMm=5, gapMm=5, ifRevision=rev)
    if control:
        try:
            call("print_plates", args)
        except RuntimeError as e:
            if "does not fit the bed" not in str(e):
                raise
            summary.update(plates=0, printedParts=0, failure="does not fit the bed")
        else:
            raise ValueError("Original part fits, revisit this control")
    else:
        source = call("export", dict(format="3mf", ifRevision=rev))
        plates = print_plates.deliver(call, args, output)
        summary.update(cases.verify_plates(plates, args, source, panel.side))
    if after != calibrate.export(call, rev):
        raise ValueError("Print preparation changed the assembly")
    summary.update(seamsMm=cuts, totalToolCalls=len(calls))
    files.update({"scene.json": after["json"], "model.glb": after["glb"], "print.json": args,
                  "report.json": dict(summary, discovery=ranked, calls=calls, split=report, walls=walls),
                  "checks.json": dict(checks=checks)})
    for filename, data in files.items():
        (output / filename).write_bytes(data if isinstance(data, bytes) else pretty(data).encode())
    print(pretty({name: summary}), end="", flush=True)
    return recipe, cuts


def main():
    parser = argparse.ArgumentParser(description=__doc__, allow_abbrev=False)
    parser.add_argument("feta", help="Feta executable")
    parser.add_argument("--control", action="store_true", help="Try the intact panel on the same bed")
    parser.add_argument("--display-pick", type=Path, help="Fresh Build station pick on the display")
    parser.add_argument("-o", "--output", type=Path, required=True)
    args = parser.parse_args()
    try:
        args.output.mkdir(parents=True)
        saved = initial = None
        for name in ("display", "revised", "sensor"):
            pick = args.display_pick if name == "display" else None
            with server(args.feta) as child:
                recipe, cuts = run(print_plates.client(child), name, args.output / name,
                                   args.control, saved if name == "revised" else None, pick)
            if name == "display":
                saved, initial = recipe, cuts
            if name == "revised" and not args.control and cuts == initial:
                raise ValueError("Moved ports did not trigger a new split")
    except (OSError, RuntimeError, ValueError, TypeError, KeyError, IndexError, BadZipFile) as error:
        parser.error(str(error))


if __name__ == "__main__":
    main()
