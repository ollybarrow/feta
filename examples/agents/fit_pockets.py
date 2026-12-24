"""Fit blind recesses around named inserts and verify independent drawing points over MCP."""

import argparse
from hashlib import sha256
import json
from pathlib import Path
import subprocess
from tempfile import TemporaryDirectory

import calibrate
from extend_part import bind_viewer
import pocket_cases
from surface import connect, measure_parts, pretty, read_object, record_calls


TOOL = "scene_fit_pockets"


def bind(call, case, pick):
    scene = call("model_recipe", case.build)["scene"]
    scene["name"] = case.scene_name
    revision = call("load", dict(scene=scene, ifRevision=0))["revision"]
    before = calibrate.export(call, revision)
    fixed = [p["name"] for p in scene["parts"] if p["name"] != case.panel]
    selection = read_object(pick) if pick else dict(
        scene=scene["name"], part=case.panel, instruction=case.instruction, lockParts=fixed,
        pointSource="pickedSurface", pointM=case.point)
    request = bind_viewer(call, selection, revision)
    if (request["instruction"] != case.instruction or request["part"] != case.panel
            or sorted(request["lockParts"]) != sorted(fixed)
            or request["sourceSha256"] != sha256(before["json"]).hexdigest()):
        raise ValueError("Expected the reviewed request, part and assembly")
    return before, request


def through_control(call, case, revision, before):
    # The through cutter cannot seat a component that stops inside the stock.
    for source in case.depths:
        try:
            call("scene_fit_opening", dict(parts=[case.panel], fromPart=source,
                                           clearanceMm=0.25, ifRevision=revision))
        except RuntimeError as error:
            if "reach both faces" not in str(error):
                raise
        else:
            raise ValueError("Unexpectedly accepted through cut")
    if calibrate.export(call, revision) != before:
        raise ValueError("Through-cut control changed the scene")


def cut(call, case, revision, recipe):
    job = dict(steps=[dict(op="model_recipe", args=recipe)], ifRevision=revision)
    preview = call("transaction", dict(job, dryRun=True))
    if not preview["pass"] or preview["committed"] or preview["changedParts"] != [case.panel]:
        raise ValueError("Unexpected pocket preview")
    step = preview["recipes"][0]["steps"][0]
    pockets = step["pockets"]
    if step["bakedParts"] != [case.panel] or [p["fromPart"] for p in pockets] != list(case.depths):
        raise ValueError("Unexpected panel or inserts")
    for pocket in pockets:
        depth = case.depths[pocket["fromPart"]]
        if (abs(pocket["depthMm"] - depth) > 0.05 or pocket["remainingMm"] < 1
                or not 0.25 <= pocket["projectedGapMm"] <= 0.30):
            raise ValueError("Unexpected pocket depth, floor or side clearance")
    result = call("transaction", job)
    if (not result["committed"] or result["revision"] != revision + 1
            or result["changedParts"] != [case.panel] or result["recipes"][0]["steps"][0] != step):
        raise ValueError("Commit differs from the preview")
    panel, = call("inspect_geometry", dict(parts=[case.panel], ifRevision=revision+1))["parts"]
    if not panel["watertight"] or not panel["volumeM3"] or panel["topology"]["components"] != 1:
        raise ValueError("Expected a closed oriented panel")
    return calibrate.export(call, revision + 1), pockets, panel


def run(send, case, pick, control, replay, output):
    call, calls = record_calls(send)
    ranked = call("discover_tools", dict(query="fit pockets", limit=4))["ranked"]
    before, request = bind(call, case, pick)
    rev = request["revision"]
    checks = [dict(name=case.panel, unit="mm", tolerance=0.05, points=case.samples)]
    seed, = measure_parts(call, before["glb"], checks, grouped=True)
    if seed["pass"]:
        raise ValueError("Expected the original panel to miss the requested seats")
    summary = dict(panel=case.panel, lockedParts=len(request["lockParts"]), pointCount=seed["pointCount"],
                   seedPeakMm=seed["delivered"]["maxErrorMm"], seedMisses=seed["delivered"]["outsideTolerance"])
    files = {"seed.json": before["json"], "seed.glb": before["glb"], "request.json": request,
             "build.json": case.build, "checks.json": dict(checks=checks)}
    report = dict(control=control, discovery=ranked, seed=seed, calls=calls)
    recipe = None
    if control:
        through_control(call, case, rev, before)
        if case.panel == "Bezel":
            # Test the layer workaround separately, after checking the rejected revision.
            combined = pocket_cases.layers(call, json.loads(before["json"]))
            revision = call("load", dict(scene=combined, ifRevision=rev))["revision"]
            solid, = call("inspect_geometry", dict(parts=[case.panel], ifRevision=revision))["parts"]
            glb = call("export", dict(format="glb", ifRevision=revision))
            comparison, = measure_parts(call, glb, checks, grouped=True)
            report["layers"] = dict(geometry=solid, delivered=comparison)
            summary.update(layersWatertight=solid["watertight"], layersPassedSamples=comparison["pass"],
                           layersNonManifoldEdges=solid["topology"]["non_manifold_edges"])
    else:
        args = dict(parts=[case.panel], fromParts=list(case.depths), clearanceMm=0.25, minFloorMm=1)
        fields = call("discover_tools", dict(name=TOOL))["tool"]["inputSchema"]["properties"]
        if TOOL not in ranked or not args.keys() <= fields.keys():
            raise ValueError("Missing pocket tool or schema")
        plan = dict(lockParts=request["lockParts"], steps=[dict(op=TOOL, args=args)])
        recipe = replay if replay is not None else plan
        if recipe != plan:
            raise ValueError("Repositioned inserts should accept the same recipe")
        after, pockets, panel = cut(call, case, rev, recipe)
        drift = calibrate.locked_parts(call, before, after, request["lockParts"])
        model, = measure_parts(call, after["glb"], checks, grouped=True)
        if not model["pass"]:
            raise ValueError(f"Reopened GLB missed the drawing: {model}")
        summary.update(lockedDriftMm=drift, modelPeakMm=model["delivered"]["maxErrorMm"],
                       modelMisses=model["delivered"]["outsideTolerance"],
                       gapsMm=[p["projectedGapMm"] for p in pockets])
        report.update(pockets=pockets, geometry=panel, delivered=model)
        files.update({"recipe.json": recipe, "scene.json": after["json"], "model.glb": after["glb"]})
    summary["totalToolCalls"] = len(calls)
    files["report.json"] = dict(report, **summary)
    output.mkdir()
    for name, data in files.items():
        with (output / name).open("xb") as stream:
            stream.write(data if isinstance(data, bytes) else pretty(data).encode())
    return summary, recipe


def review(binary, output, panel):
    # Coplanar inserts obscure the seats and fight for depth on the uncut stock.
    # Compare only the changed panel, then show it installed in the full model.
    checks = ["--checks", output / "checks.json"]
    with TemporaryDirectory() as tmp:
        before, after = Path(tmp) / "seed.json", Path(tmp) / "scene.json"
        for path in (before, after):
            scene = read_object(output / path.name)
            part, = (p for p in scene["parts"] if p["name"] == panel)
            scene.update(parts=[part], name=f'{scene["name"]} · {panel}')
            path.write_text(pretty(scene), encoding="utf-8")
        subprocess.run([binary, "visualize", after, "--compare", before, *checks,
                        "-o", output / "review.html"], check=True, stdout=subprocess.DEVNULL)
    subprocess.run([binary, "visualize", output / "scene.json", *checks,
                    "-o", output / "assembly.html"], check=True, stdout=subprocess.DEVNULL)


def main():
    parser = argparse.ArgumentParser(description=__doc__, allow_abbrev=False)
    parser.add_argument("feta", help="Feta executable")
    parser.add_argument("--case", choices=["display", "plate", "both"], default="both")
    parser.add_argument("--control", action="store_true", help="Try the through cutter and measure the unchanged seed")
    parser.add_argument("--display-pick", type=Path, help="Fresh Build station request on the Beacon seed")
    parser.add_argument("-o", "--output", type=Path, required=True)
    args = parser.parse_args()
    groups = {"display": ["display"], "plate": ["plate", "shifted"]}
    if args.display_pick and args.case == "plate":
        parser.error("--display-pick requires the display example")
    try:
        args.output.mkdir(parents=True)
        saved = None
        for name in groups.get(args.case, groups["display"] + groups["plate"]):
            output = args.output / name
            case = pocket_cases.display() if name == "display" else pocket_cases.plate(name == "shifted")
            pick = args.display_pick if name == "display" else None
            with subprocess.Popen([args.feta, "mcp", "--compact"], encoding="utf-8",
                                  stdin=subprocess.PIPE, stdout=subprocess.PIPE) as server:
                summary, recipe = run(connect(server), case, pick, args.control, saved, output)
            print(pretty({name: summary}), end="", flush=True)
            if name == "plate":
                saved = recipe
            if not args.control:
                review(args.feta, output, case.panel)
    except (OSError, RuntimeError, ValueError, KeyError, TypeError, IndexError,
            subprocess.CalledProcessError) as error:
        parser.error(str(error))


if __name__ == "__main__":
    main()
