"""Turn the fitted Caldera and Lumen skins into checked 3MF solids over compact MCP."""

import argparse
from hashlib import sha256
import json
import math
from pathlib import Path

import calibrate
from extend_part import bind_viewer
from fascia.vanes import VANES
from fit_keyholes import server
import intake
from set_span import literal
from surface import connect, pretty, read_object, record_calls
from thicken_checks import inspect

TOOL = "scene_thicken"


def discover(call, control):
    ranked = call("discover_tools", dict(query="thicken surface", limit=4))["ranked"]
    if not control:
        fields = call("discover_tools", dict(name=TOOL))["tool"]["inputSchema"]["properties"]
        schema = call("discover_tools", dict(name="model_recipe"))["tool"]["inputSchema"]
        ops = schema["properties"]["steps"]["items"]["properties"]["op"]["enum"]
        if (TOOL not in ranked or TOOL not in ops
                or not {"parts", "thicknessMm", "minWallMm", "reverse"} <= fields.keys()):
            raise ValueError("Missing surface thickening or recipe support")
    return ranked


def plan(call, source, rev, case):
    # Fixed agent interpretations for these two examples. On Lumen add
    # material away from the bezel, keeping the survey as the underside.
    if case == "display":
        names = ["Sun visor"]
        intent = "Give this visor a 2 mm wall above its measured face. Keep the case and LEDs fixed."
        args = dict(thicknessMm=2, reverse=True)
    else:
        names = VANES
        intent = ("Make this vane and the other seven 1.2 mm thick behind their measured faces. "
                  "Keep the lamps, grille and everything else fixed.")
        args = dict(thicknessMm=1.2)
    scene = json.loads(source)
    parts = {p["name"]: p for p in scene["parts"]}
    grid = parts[names[0]]["shape"]["grid"]
    pick = grid[len(grid) // 2][len(grid[0]) // 2]
    locks = [name for name in parts if name not in names]
    selection = dict(scene=scene["name"], part=names[0], targets=names, instruction=intent,
                     pointM=pick, pointSource="pickedSurface", lockParts=locks)
    request = bind_viewer(call, selection, rev)
    if (request["sourceSha256"] != sha256(source).hexdigest()
            or any(request[k] != v for k, v in selection.items())):
        raise ValueError("Different selection, brief, locks or source model")
    args.update(parts=list(map(literal, names)), minWallMm=.8)
    recipe = dict(lockParts=list(map(literal, locks)), steps=[dict(op=TOOL, args=args)])
    return request, recipe


def install(call, request, recipe):
    rev, names = request["revision"], request["targets"]
    job = dict(ifRevision=rev, steps=[dict(op="model_recipe", args=recipe)])
    preview = call("transaction", dict(job, dryRun=True))
    step, = preview["recipes"][0]["steps"]
    if (preview["committed"] or not preview["pass"] or step["bakedParts"]
            or sorted(preview["changedParts"]) != sorted(names)
            or sorted(p["name"] for p in step["panels"]) != sorted(names)):
        raise ValueError("Expected an editable panel for each selected surface")
    args = recipe["steps"][0]["args"]
    for panel in step["panels"]:
        if panel["thicknessMm"] != args["thicknessMm"]:
            raise ValueError("Preview used the wrong thickness")
        for measured in (panel["native"], panel["packed"]):
            if (not measured["watertight"] or not measured["orientationOk"]
                    or not measured["opposingHits"] or measured["minWallMm"] < args["minWallMm"]):
                raise ValueError(f"Unverified panel in preview: {panel['name']}")
    result = call("transaction", job)
    if (not result["committed"] or result["revision"] != rev + 1
            or result["changedParts"] != preview["changedParts"]
            or result["recipes"] != preview["recipes"]):
        raise ValueError("Committed a different proposal")
    return result["revision"], step["panels"]


def check_shapes(before, after, args):
    parts = {p["name"]: p for p in json.loads(after)["parts"]}
    for source in json.loads(before)["parts"]:
        name = source["name"]
        if name in args["parts"]:
            reference = source.pop("shape")
            panel = parts[name].pop("shape")
            if reference.pop("type") != "spline_surface":
                raise ValueError("Expected an open reference surface")
            reference["flip"] ^= args.get("reverse", False)
            if (panel["type"] != "spline_panel" or reference != panel["surface"]
                    or not math.isclose(panel["thickness"] * 1000, args["thicknessMm"])
                    or source != parts[name]):
                raise ValueError(f"Unexpected surface, thickness or finish on {name}")


def inspect_parts(call, isolated, revision, names, original=None, thickness=None):
    selected = call("scene_extract", dict(parts=names, name="Panels", ifRevision=revision))
    rev = isolated("load", dict(scene=selected["scene"]))["revision"]
    screen = isolated("manufacture", dict(ifRevision=rev, wallMm=.8, repair=original is None))
    if original is None:
        if screen.pop("scene") != selected["scene"]:
            raise ValueError("Expected the generic mesh repair to leave the fitted skins unchanged")
    blob = isolated("export", dict(format="3mf", ifRevision=rev))
    objects, points = inspect(blob, screen, names, original, thickness)
    return blob, dict(manufacture=screen, objects=objects), points


def run(send, isolate, folder, output, control):
    call, calls = record_calls(send)
    isolated, checks_log = record_calls(isolate)
    ranked = discover(call, control)
    seed = read_object(folder / "scene.json")
    rev = call("load", dict(scene=seed, ifRevision=0))["revision"]
    before = calibrate.export(call, rev)
    request, recipe = plan(call, before["json"], rev, folder.name)
    names = request["targets"]
    checks = read_object(folder / "checks.json")
    if (sorted(row["name"] for row in checks["checks"]) != sorted(names)
            or any(row["unit"] != "mm" or row["tolerance"] != .3 or len(row["points"]) != 323
                   for row in checks["checks"])):
        raise ValueError("Expected 323 independent checks per part at 0.30 mm")
    initial = intake.score(call, before["glb"], checks["checks"], True)
    if not initial["pass"]:
        raise ValueError("The fitted surfaces already miss the independent survey")
    sheets, prior, vertices = inspect_parts(call, isolated, rev, names)
    summary = dict(control=control, parts=len(names), seedPeakMm=initial["maxErrorMm"],
                   openEdges=sum(p["boundaryEdges"] for p in prior["objects"].values()))
    files = {"seed.json": before["json"], "seed.glb": before["glb"], "request.json": request,
             "checks.json": checks, "seed.3mf": sheets}
    report = dict(before=prior, discovery=ranked, initial=initial)
    if not control:
        final, panels = install(call, request, recipe)
        after = calibrate.export(call, final)
        args = recipe["steps"][0]["args"]
        check_shapes(before["json"], after["json"], args)
        drift = calibrate.locked_parts(call, before, after, request["lockParts"])
        fitted = intake.score(call, after["glb"], checks["checks"], True)
        if not fitted["pass"] or set(fitted["parts"]) != set(names):
            raise ValueError("The exported GLB misses the independent survey")
        blob, result, _ = inspect_parts(call, isolated, final, names, vertices, args["thicknessMm"])
        solids = result["objects"].values()
        rows = result["manufacture"]["parts"]
        summary.update(closedSolids=len(rows), minWallMm=min(p["min_wall_mm"] for p in rows),
                       boundaryEdges=sum(p["boundary_edges"] for p in rows),
                       volumeMm3=sum(p["volumeMm3"] for p in solids),
                       maxOffsetErrorMm=max(p["maxOffsetErrorMm"] for p in solids),
                       overhangFaces=sum(p["overhang_faces"] for p in rows),
                       lockedParts=len(request["lockParts"]), lockedDriftMm=drift,
                       heldOutCount=fitted["pointCount"], heldOutPeakMm=fitted["maxErrorMm"],
                       retainedVertices=sum(map(len, vertices.values())))
        report.update(after=result, panels=panels, fitted=fitted)
        files.update({"recipe.json": recipe, "scene.json": after["json"],
                      "model.glb": after["glb"], "panels.3mf": blob})
        if folder.name == "caldera":
            files["ideal.glb"] = (folder / "ideal.glb").read_bytes()
    summary["totalToolCalls"] = len(calls) + len(checks_log)
    files["report.json"] = dict(summary, **report, calls=calls, inspectionCalls=checks_log)
    output.mkdir()
    for name, value in files.items():
        (output / name).write_bytes(value if isinstance(value, bytes) else pretty(value).encode())
    return summary


def main():
    parser = argparse.ArgumentParser(description=__doc__, allow_abbrev=False)
    parser.add_argument("feta")
    parser.add_argument("source", type=Path, help="Output directory of fit_surface_views.py")
    parser.add_argument("--case", choices=["caldera", "display", "both"], default="both")
    parser.add_argument("--control", action="store_true", help="Screen just the fitted surfaces")
    parser.add_argument("-o", "--output", type=Path, required=True)
    args = parser.parse_args()
    try:
        args.output.mkdir(parents=True)
        cases = ("caldera", "display") if args.case == "both" else (args.case,)
        results = {}
        for case in cases:
            with server(args.feta) as child, server(args.feta) as inspection:
                results[case] = run(connect(child), connect(inspection), args.source / case,
                                    args.output / case, args.control)
        print(pretty(results), end="")
    except (RuntimeError, OSError, ValueError, TypeError, KeyError, IndexError) as error:
        parser.error(str(error))


if __name__ == "__main__":
    main()
