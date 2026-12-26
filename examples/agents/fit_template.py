"""Replay two display selections and a sensor panel with tilted, synthetic reference images."""

import argparse
import base64
from hashlib import sha256
import json
from pathlib import Path

import calibrate
from extend_part import bind_viewer
from fit_keyholes import server
from hatch_cases import panel
from surface import connect, measure_parts, pretty, read_object, record_calls
import template_cases as cases

TOOL = "scene_fit_template"


def selection(scene, drawing, revised):
    if drawing.side:
        instruction = "Cut this side panel to match the openings in the angled template."
    elif revised:
        instruction = "Update just this window to match the new template. Keep the mounting holes."
    else:
        instruction = "Cut the window in this bezel to match the angled template. Keep the mounting holes."
    locked = [p["name"] for p in scene["parts"] if p["name"] != drawing.name]
    return dict(scene=scene["name"], part=drawing.name, lockParts=locked,
                pointSource="pickedSurface", pointM=[.003, 0, 0] if drawing.side else [0, .033, .0235],
                instruction=instruction+" Work to 0.15 mm and leave everything else fixed.")


def propose(call, request, encoded, ranked, revised):
    schema = call("discover_tools", dict(name=TOOL))["tool"]["inputSchema"]
    args = dict(parts=[request["part"]], imageBase64=encoded, toleranceMm=.15)
    if revised:
        args["maxChangeMm"] = 8
    if TOOL not in ranked or not args.keys() <= schema["properties"].keys():
        raise ValueError("Missing template tool or schema")
    proposal = call(TOOL, dict(args, ifRevision=request["revision"]))
    recipe = dict(steps=[dict(op=TOOL, args=args)], lockParts=request["lockParts"])
    return recipe, proposal["template"]


def apply(call, drawing, plan, rev, control):
    steps = plan["steps"] if control else [dict(op="model_recipe", args=plan)]
    job = dict(steps=steps, ifRevision=rev)
    preview = call("transaction", dict(job, dryRun=True))
    if not preview["pass"] or preview["committed"] or preview["changedParts"] != [drawing.name]:
        raise ValueError("Unexpected template preview scope")
    result = call("transaction", job)
    if (not result["committed"] or result["revision"] != rev+1
            or result["changedParts"] != preview["changedParts"]
            or result.get("recipes") != preview.get("recipes")):
        raise ValueError("Commit differs from preview")
    part, = call("inspect_geometry", dict(parts=[drawing.name], ifRevision=rev+1))["parts"]
    if not part["watertight"] or part["volumeM3"] <= 0 or part["topology"]["components"] != 1:
        raise ValueError("Expected one closed solid")
    return None if control else result["recipes"][0]["steps"][0]["template"]


def verify(before, after, drawing, control, revised, report):
    def names(snapshot):
        return [p["name"] for p in json.loads(snapshot["json"])["parts"]]

    if names(before) != names(after):
        raise ValueError("Unexpected assembly membership")
    old, new = (panel(snapshot, drawing.name) for snapshot in (before, after))
    prior = old["shape"].pop("holes", [])
    holes = new["shape"].pop("holes")
    if old != new or len(holes) != len(drawing.target()):
        raise ValueError("Expected unchanged stock and a complete pattern")
    if not drawing.side and [h for h in prior if h["type"] == "circle"] != [
            h for h in holes if h["type"] == "circle"]:
        raise ValueError("Approved bores changed")
    if control:
        return
    counts = tuple(report[k] for k in ("added", "revised", "preserved"))
    expected = (6, 0, 0) if drawing.side else ((0, 1, 4) if revised else (1, 0, 4))
    if counts != expected or sorted(f["index"] for f in report["features"]) != list(range(len(holes))):
        raise ValueError("Unexpected opening assignment")
    if sorted(h["type"] for h in holes) != ["circle"]*len(drawing.bores)+["rectangle"]:
        raise ValueError("Expected analytic circles and a window")
    for feature in report["features"]:
        kind = holes[feature["index"]]["type"]
        action = "revised" if revised else "added"
        if not drawing.side and kind == "circle":
            action = "preserved"
        if feature["type"] != kind or feature["action"] != action:
            raise ValueError("Mismatched opening or edit action")
    if not all(0 <= report[k] <= .15 for k in ("nativeMaxMm", "packedMaxMm")):
        raise ValueError("Unexpected wall residual")


def run(send, case, output, control, pick):
    call, calls = record_calls(send)
    ranked = call("discover_tools", dict(query="fit perspective template", limit=5))["ranked"]
    drawing = cases.drawing(case)
    revised = case == "revised"
    if revised:
        rev = 2  # Use the first display edit as the starting point.
    else:
        rev = call("load", dict(scene=cases.seed(call, drawing.side), ifRevision=0))["revision"]
    before = calibrate.export(call, rev)
    brief = selection(json.loads(before["json"]), drawing, revised)
    request = bind_viewer(call, read_object(pick) if pick else brief, rev)
    if (any(request[k] != v for k, v in brief.items() if k != "pointM")
            or request["sourceSha256"] != sha256(before["json"]).hexdigest()):
        raise ValueError("Expected the reviewed brief, part and source revision")
    image = drawing.image()
    digest = sha256(image).hexdigest()
    if request.setdefault("referenceSha256", digest) != digest:
        raise ValueError("Request references a different image")
    encoded = base64.b64encode(image).decode("ascii")
    files = {"seed.json": before["json"], "seed.glb": before["glb"],
             "request.json": request, "reference.png": image}
    if control:
        plan, trace, observed = cases.control(call, panel(before, drawing.name), drawing, encoded, rev)
        files.update({"trace.json": trace, "control.json": plan})
    else:
        plan, proposal = propose(call, request, encoded, ranked, revised)
        files["recipe.json"] = plan
    report = apply(call, drawing, plan, rev, control)
    if not control:
        if proposal != report:
            raise ValueError("Standalone and recipe reports disagree")
        observed = [f["centerMm"]+f["sizeMm"] for f in report["features"]]
    after = calibrate.export(call, rev+1)
    drift = calibrate.locked_parts(call, before, after, request["lockParts"])
    verify(before, after, drawing, control, revised, report)
    checks = drawing.checks()
    walls, = measure_parts(call, after["glb"], checks, grouped=True)
    errors = cases.errors(drawing, observed)
    if not control and (not walls["pass"] or max(errors["peakCentreMm"], errors["peakSizeMm"]) > .15):
        raise ValueError(f"Reference or delivered walls outside tolerance: {errors}")
    summary = dict(lockedParts=len(request["lockParts"]), lockedDriftMm=drift,
                   samples=walls["pointCount"], peakMm=walls["delivered"]["maxErrorMm"],
                   totalToolCalls=len(calls), peakCentreMm=errors["peakCentreMm"],
                   peakSizeMm=errors["peakSizeMm"])
    files.update({"scene.json": after["json"], "model.glb": after["glb"], "checks.json": dict(checks=checks),
                  "report.json": dict(summary, **errors, control=control, discovery=ranked, calls=calls,
                                      template=report, walls=walls)})
    output.mkdir()
    for filename, value in files.items():
        (output / filename).write_bytes(value if isinstance(value, bytes) else pretty(value).encode())
    print(pretty({case: summary}), end="", flush=True)


def main():
    parser = argparse.ArgumentParser(description=__doc__, allow_abbrev=False)
    parser.add_argument("feta")
    parser.add_argument("-o", "--output", required=True, type=Path)
    parser.add_argument("--control", action="store_true", help="Replay the orthographic trace")
    parser.add_argument("--display-pick", type=Path, help="Fresh Build station pick on the original bezel")
    args = parser.parse_args()
    try:
        args.output.mkdir(parents=True)
        with server(args.feta) as child:
            call = connect(child)
            run(call, "display", args.output / "display", args.control, args.display_pick)
            run(call, "revised", args.output / "revised", args.control, None)
        with server(args.feta) as child:
            run(connect(child), "sensor", args.output / "sensor", args.control, None)
    except (KeyError, RuntimeError, OSError, ValueError, TypeError, IndexError) as error:
        parser.error(str(error))


if __name__ == "__main__":
    main()
