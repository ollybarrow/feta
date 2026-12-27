"""Fit the solids from solid_sections.py against fixed neighbours over compact MCP."""

import argparse
import base64
from hashlib import sha256
import json
import math
from pathlib import Path

import calibrate
from extend_part import bind_viewer
from fascia.vanes import VANES
from fit_keyholes import server
import intake
import solid_survey
from surface import connect, pretty, record_calls

TOOL = "scene_fit_clearance"
BRIEFS = {
    "caldera": ("Clear the brake ducts by at least 1 mm. Check this vane and the other seven. "
                "Move only the ones that need it, up to 8 mm. Keep their shapes and everything else fixed."),
    "display": ("Leave 1 mm for a gasket between this visor and the bezel. Move the visor at "
                "most 2 mm. Keep its shape, the case, display and mounting posts fixed."),
}


def discover(call, control):
    ranked = call("discover_tools", dict(query="clearance" if control else "fit clearance", limit=4))["ranked"]
    tool = "scene_translate" if control else TOOL
    fields = call("discover_tools", dict(name=tool))["tool"]["inputSchema"]["properties"]
    recipe = call("discover_tools", dict(name="model_recipe"))["tool"]["inputSchema"]
    ops = recipe["properties"]["steps"]["items"]["properties"]["op"]["enum"]
    required = {"parts", "offset"} if control else {"parts", "clearanceMm", "maxMoveMm"}
    if tool not in ops or not required <= fields.keys() or (not control and tool not in ranked):
        raise ValueError("Missing clearance tool or recipe support")
    return ranked


def selection(call, source, revision, case):
    scene = json.loads(source)
    parts = {p["name"]: p for p in scene["parts"]}
    names = VANES if case == "caldera" else ["Sun visor"]
    rings = parts[names[0]]["shape"]["sections"]
    brief = dict(scene=scene["name"], part=names[0], targets=names, instruction=BRIEFS[case],
                 pointSource="pickedSurface", pointM=rings[len(rings) // 2][0],
                 lockParts=[name for name in parts if name not in names])
    request = bind_viewer(call, brief, revision)
    if (request["sourceSha256"] != sha256(source).hexdigest() or request["revision"] != revision
            or any(request[k] != v for k, v in brief.items())):
        raise ValueError("Unexpected pick, source scene or revision")
    return request


def plan(request, limit, control):
    names = request["targets"]
    if not control:
        args = dict(parts=names, clearanceMm=1, maxMoveMm=limit)
        steps = [dict(op=TOOL, args=args)]
    else:
        # Fixed estimates from a prior native-only translation sweep. The
        # control has these offsets up front and does no further searching.
        offsets = [([names[0]], [0, 0, .00101])] if len(names) == 1 else [
            (names[:2], [0, .00608, 0]), (names[-2:], [0, -.00508, 0])]
        steps = [dict(op="scene_translate", args=dict(parts=parts, offset=v)) for parts, v in offsets]
    return dict(steps=steps, lockParts=request["lockParts"])


def install(call, rev, recipe, pairs):
    job = dict(ifRevision=rev, steps=[dict(op="model_recipe", args=recipe)])
    preview = call("transaction", dict(job, dryRun=True))
    steps = preview["recipes"][0]["steps"]
    if (not preview["pass"] or preview["committed"] or any(s["bakedParts"] for s in steps)
            or sorted(preview["changedParts"]) != sorted(pairs)):
        raise ValueError("Expected a preview of only the editable parts touching their neighbours")
    result = call("transaction", job)
    if (not result["committed"] or result["revision"] != rev+1
            or result["changedParts"] != preview["changedParts"] or result["recipes"] != preview["recipes"]):
        raise ValueError("Different proposal committed")
    try:
        call("transaction", job)
    except RuntimeError as error:
        if error.args[0]["code"] != "revision_conflict":
            raise
    else:
        raise ValueError("Stale request accepted")
    return result["revision"], steps


def measure(call, pairs, rev, glb):
    encoded = base64.b64encode(glb).decode("ascii")
    gaps = {}
    for a, b in pairs.items():
        native = call("measure_between", dict(a=a, b=b, ifRevision=rev))
        packed = call("measure_between", dict(a=a, b=b, glbBase64=encoded))
        if packed["source"] != "glb":
            raise ValueError("Expected an independent GLB measurement")
        gaps[a] = dict(neighbour=b, nativeMm=native["distance"]*1000, packedMm=packed["distance"]*1000)
    return gaps


def verify_shape(call, before, after, names, limit):
    def sections(data):
        return {p["name"]: p["shape"]["sections"] for p in json.loads(data["json"])["parts"]
                if p["name"] in names and p["shape"]["type"] == "section_loft"}

    old, new = sections(before), sections(after)
    offsets = {}
    for name in names:
        a, b = old[name], new[name]
        delta = [y-x for x, y in zip(a[0][0], b[0][0], strict=True)]
        offsets[name] = [d*1000 for d in delta]
        if math.hypot(*offsets[name]) > limit + 1e-6:
            raise ValueError(f"Excessive travel on {name}")
        for row, updated in zip(a, b, strict=True):
            for point, target in zip(row, updated, strict=True):
                if math.dist([x+d for x, d in zip(point, delta, strict=True)], target) > 1e-10:
                    raise ValueError(f"Unexpected deformation of {name}")
    scores = []
    for face in (0, 1):
        checks = solid_survey.witnesses(names, face)
        for check in checks:
            shift = offsets[check["name"]]
            for point in check["points"]:
                point[:] = [x+d for x, d in zip(point, shift, strict=True)]
        scores.append(intake.score(call, after["glb"], checks, True))
    if not all(row["pass"] for row in scores):
        raise ValueError("Translated solid missed held-out samples")
    return offsets, scores


def run(send, source, output, case, control):
    call, calls = record_calls(send)
    ranked = discover(call, control)
    rev = call("load", dict(scene=json.loads(source.read_bytes()), ifRevision=0))["revision"]
    before = calibrate.export(call, rev)
    request = selection(call, before["json"], rev, case)
    names = request["targets"]
    limit = 8 if case == "caldera" else 2
    if case == "caldera":
        pairs = {n: "Brake duct " + n[-1] for n in names[:2] + names[-2:]}
    else:
        pairs = {"Sun visor": "Bezel"}
    hits = call("detect_interference", dict(clearance=.001, limit=128, ifRevision=rev))
    affected = {name for hit in hits["hits"] for name in (hit["a"], hit["b"]) if name in names}
    if hits["truncated"] or affected != set(pairs):
        raise ValueError("Unexpected source interference list")
    original = measure(call, pairs, rev, before["glb"])
    if any(max(row["nativeMm"], row["packedMm"]) > .0001 for row in original.values()):
        raise ValueError("Expected the uncorrected solid benchmark")
    recipe = plan(request, limit, control)
    final, steps = install(call, rev, recipe, pairs)
    after = calibrate.export(call, final)
    fixed = request["lockParts"] + [n for n in names if n not in pairs]
    drift = calibrate.locked_parts(call, before, after, fixed)
    gaps = measure(call, pairs, final, after["glb"])
    offsets, scores = verify_shape(call, before, after, names, limit)
    passed = all(1 <= min(row["nativeMm"], row["packedMm"]) <= 1.05 for row in gaps.values())
    if control and any(row["nativeMm"] < 1 for row in gaps.values()):
        raise ValueError("Expected the native-only estimates to meet the nominal gap")
    if not control:
        reported = {p["part"]: p["offsetMm"] for p in steps[0]["clearance"]["parts"]}
        if not passed or any(math.dist(reported[n], offsets[n]) > 1e-5 for n in pairs):
            raise ValueError("Clearance or offset mismatch on export")
    summary = dict(control=control, passCheck=passed, recipeSteps=len(steps), sourceHits=hits["count"],
                   fixedParts=len(fixed), lockedDriftMm=drift, totalToolCalls=len(calls), gaps=gaps,
                   heldOutCount=sum(s["pointCount"] for s in scores), peakMm=max(s["maxErrorMm"] for s in scores))
    report = dict(summary, sourceGaps=original, steps=steps, offsetsMm=offsets, scores=scores,
                  surfaceOnlyNeighbours=sorted(set(hits["surfaceOnly"]) & set(pairs.values())),
                  discovery=ranked, calls=calls, revision=final)
    output.mkdir()
    for name, data in {"seed.json": before["json"], "seed.glb": before["glb"],
                       "scene.json": after["json"], "model.glb": after["glb"],
                       "recipe.json": recipe, "request.json": request, "report.json": report}.items():
        (output / name).write_bytes(data if isinstance(data, bytes) else pretty(data).encode())
    return summary


def main():
    parser = argparse.ArgumentParser(description=__doc__, allow_abbrev=False)
    parser.add_argument("feta")
    parser.add_argument("solids", type=Path, help="Output from solid_sections.py")
    parser.add_argument("-o", "--output", type=Path, required=True)
    parser.add_argument("--case", choices=["caldera", "display", "both"], default="both")
    parser.add_argument("--control", action="store_true", help="Use precomputed native translation estimates")
    args = parser.parse_args()
    try:
        args.output.mkdir(parents=True)
        for case in ("caldera", "display") if args.case == "both" else (args.case,):
            source = args.solids / case / "scene.json"
            with server(args.feta) as child:
                result = run(connect(child), source, args.output / case, case, args.control)
                print(case, pretty(result), end="")
    except (RuntimeError, OSError, ValueError, TypeError, KeyError, IndexError) as error:
        parser.error(str(error))


if __name__ == "__main__":
    main()
