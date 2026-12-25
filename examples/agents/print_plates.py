"""Replay an agent's selected mounting change through to verified 3MF plates."""

import argparse
import base64
from hashlib import sha256
from io import BytesIO
import json
from pathlib import Path
from zipfile import BadZipFile, ZipFile

import calibrate
import display_case
import fit_keyholes as fit
import keyhole_cases as cases
import plate_checks
from extend_part import bind_viewer
from surface import connect, measure_parts, pretty, record_calls

TOOL = "print_plates"


def client(server):
    send = connect(server)

    def call(name, args):
        if name != TOOL:
            return send(name, args)
        params = dict(name=name, arguments=args)
        rpc = dict(jsonrpc="2.0", id="plates", method="tools/call", params=params)
        print(json.dumps(rpc, allow_nan=False), file=server.stdin, flush=True)
        response = json.loads(server.stdout.readline())
        if response.get("id") != "plates" or "error" in response or response["result"].get("isError"):
            raise RuntimeError(response)
        result = response["result"]
        meta = result["structuredContent"]
        resource = result["content"][0]["resource"]
        data = base64.b64decode(resource["blob"], validate=True)
        if (resource["mimeType"] != "application/zip" or len(data) != meta["bytes"]
                or meta["revision"] != args["ifRevision"]):
            raise ValueError("Unexpected plate delivery")
        return data, meta["manifest"]

    return call


def control(call, args, output):
    names, revision = args["parts"], args["ifRevision"]
    settings = dict(orientation="auto", separate=True, bed_mm=args["bedMm"],
                    gap_mm=args["gapMm"], margin_mm=args["marginMm"])
    try:
        call("print", dict(settings=dict(settings, parts=names), ifRevision=revision))
    except RuntimeError as error:
        if "could not fit all print groups" not in str(error):
            raise
    else:
        raise ValueError("Single plate now fits, revisit control")

    # The old client must supply the grouping and retrieve each file locally.
    groups = ([[names[0], *names[3:]], [names[1]], [names[2]]] if "Frame" in names
              else [[names[0]], names[1:]])
    plates = []
    for index, parts in enumerate(groups, 1):
        folder = output / f"plate-{index:02}"
        reply = call("print", dict(settings=dict(settings, parts=parts), ifRevision=revision,
                                   dir=str(folder.absolute())))
        if reply["revision"] != revision or not reply["geometry_ok"]:
            raise ValueError("Unexpected control plate revision or geometry")
        report = json.loads((folder / "report.json").read_bytes())
        plates.append((report["layout"], (folder / "plate.3mf").read_bytes()))
    return plates


def deliver(call, args, output):
    data, expected = call(TOOL, args)
    with ZipFile(BytesIO(data)) as archive:
        report = json.loads(archive.read("manifest.json"))
        files = [row["file"] for row in report["plates"]]
        if (report != expected or sorted(archive.namelist()) != sorted(["manifest.json", *files])
                or files != [f"plate-{i+1:02}.3mf" for i in range(report["plateCount"])]
                or report["partCount"] != len(args["parts"]) or report["revision"] != args["ifRevision"]
                or any(report[key] != args[key] for key in ("bedMm", "marginMm", "gapMm"))):
            raise ValueError("Inconsistent package or revision")
        plates = [(row, archive.read(row["file"])) for row in report["plates"]]
    (output / "plate-set.zip").write_bytes(data)
    return plates


def run(send, options, scene, drawing, name, rev, drop, previous):
    output = options.output / name
    output.mkdir()
    call, calls = record_calls(send)
    before = calibrate.export(call, rev)
    brief = cases.intent(scene, drop, previous)
    if drawing == cases.DISPLAY:
        bed, what = [200, 160, 55], "case and four posts"
        names = ["Back", "Frame", "Bezel", *display_case.POSTS]
    else:
        bed, what = [220, 90, 55], "back and four pegs"
        names = ["Back"] + [f"Peg {i+1}" for i in range(4)]
    size = " × ".join(map(str, bed))
    brief["instruction"] += (f" Prepare only the {what} as flat 3MF plates for a {size} mm printer."
                             " Leave 5 mm between pieces and around the bed edges.")
    request = bind_viewer(call, brief, rev)
    if (any(request[k] != v for k, v in brief.items())
            or request["sourceSha256"] != sha256(before["json"]).hexdigest()):
        raise ValueError("Expected the reviewed instruction and original scene")
    # Replay the interpretation of the three known requests without a model service.
    step = dict(op=fit.TOOL, args=cases.settings(request, drop, previous))
    recipe = dict(steps=[step], lockParts=request["lockParts"])
    after, info, _ = fit.apply(call, recipe, request["revision"])
    fit.verify_bores(before, after, previous)
    fit.fit_report(info["keyholes"], drawing, drop)
    drift = calibrate.locked_parts(call, before, after, request["lockParts"])
    witnesses = cases.witnesses(drawing, drop, 0, 0)
    checks = measure_parts(call, after["glb"], witnesses, grouped=True)
    if not all(row["pass"] for row in checks):
        raise ValueError("GLB geometry failed the mounting drawing")

    revision = rev+1
    source = call("export", dict(format="3mf", ifRevision=revision))
    op = "print" if options.control else TOOL
    ranked = call("discover_tools", dict(query="print multiple plates", limit=5))["ranked"]
    schema = call("discover_tools", dict(name=op))["tool"]["inputSchema"]
    args = dict(parts=names, bedMm=bed, gapMm=5, marginMm=5, ifRevision=revision)
    keys = {"settings", "dir", "ifRevision"} if options.control else args.keys()
    if (not options.control and ranked[0] != TOOL) or not keys <= schema["properties"].keys():
        raise ValueError("Plate tool or inputs missing from discovery")
    plates = (control if options.control else deliver)(call, args, output)
    summary = plate_checks.verify(plates, args, source, drawing, drop)
    if calibrate.export(call, revision) != after:
        raise ValueError("Print preparation altered the assembly")
    summary.update(lockedParts=len(request["lockParts"]), lockedDriftMm=drift, dropMm=drop,
                   callsAfterLoad=len(calls), plateCalls=calls.count(op))
    files = {"scene.json": after["json"], "model.glb": after["glb"], "request.json": request,
             "recipe.json": recipe, "print.json": args, "seed.json": before["json"],
             "report.json": dict(summary, calls=calls, discovery=ranked, walls=checks)}
    for filename, data in files.items():
        (output / filename).write_bytes(data if isinstance(data, bytes) else pretty(data).encode())
    print(pretty({name: summary}), end="", flush=True)


def main():
    parser = argparse.ArgumentParser(description=__doc__, allow_abbrev=False)
    parser.add_argument("feta", help="Feta executable")
    parser.add_argument("--control", action="store_true", help="Split parts across single-plate calls")
    parser.add_argument("-o", "--output", type=Path, required=True)
    options = parser.parse_args()
    try:
        options.output.mkdir(parents=True)
        for drawing, tasks in [(cases.DISPLAY, [("display", 14), ("revised", 20)]), (cases.RACK, [("rack", 16)])]:
            with fit.server(options.feta) as server:
                call = client(server)
                scene = cases.seed(call, drawing)
                rev = call("load", dict(scene=scene, ifRevision=0))["revision"]
                previous = None
                for name, drop in tasks:
                    run(call, options, scene, drawing, name, rev, drop, previous)
                    previous, rev = drop, rev+1
    except (OSError, ValueError, RuntimeError, TypeError, KeyError, IndexError, BadZipFile) as error:
        parser.error(str(error))


if __name__ == "__main__":
    main()
