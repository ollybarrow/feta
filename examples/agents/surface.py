"""Fit editable surfaces or check existing models against XYZ samples via Feta MCP."""

import argparse
import base64
import itertools
import json
from pathlib import Path
import subprocess


def connect(server):
    ids = itertools.count(1)

    def send(method, params, notify=False):
        request = {"jsonrpc": "2.0", "method": method, "params": params}
        if not notify:
            request["id"] = next(ids)
        line = json.dumps(request, separators=(",", ":"), allow_nan=False)
        if len(line) > 8 * 1024 * 1024:
            raise ValueError("Request exceeds the 8 MiB MCP line limit")
        print(line, file=server.stdin, flush=True)
        if notify:
            return
        response = json.loads(server.stdout.readline())
        if "error" in response:
            raise RuntimeError(response["error"])
        if response.get("id") != request["id"]:
            raise RuntimeError("Mismatched MCP response ID")
        return response["result"]

    def call(tool, arguments):
        result = send("tools/call", {"name": tool, "arguments": arguments})
        data = result["structuredContent"]
        if result.get("isError"):
            raise RuntimeError(data["error"])
        if tool == "export":
            blob = result["content"][0]["resource"]["blob"]
            payload = base64.b64decode(blob, validate=True)
            if len(payload) != data["bytes"]:
                raise ValueError("Incomplete export")
            return payload
        return data

    send("initialize", {
        "protocolVersion": "2025-11-25", "capabilities": {},
        "clientInfo": {"name": "surface-example", "version": "1"},
    })
    send("notifications/initialized", {}, notify=True)
    return call


def read_object(path):
    def unique(pairs):
        result = dict(pairs)
        if len(result) != len(pairs):
            raise ValueError(f"Duplicate JSON key in {path}")
        return result

    data = json.loads(path.read_bytes(), object_pairs_hook=unique)
    if not isinstance(data, dict):
        raise ValueError(f"Expected a JSON object in {path}")
    return data


def measure_glb(call, model, samples):
    encoded = base64.b64encode(model).decode("ascii")
    return call("measure_surface_error", dict(samples, glbBase64=encoded))


def record_calls(request):
    calls = []

    def call(tool, args):
        calls.append(tool)
        return request(tool, args)

    return call, calls


def discover_surfaces(call):
    name = "verify_surfaces"
    query = "verify assembly surfaces"
    ranked = call("discover_tools", dict(query=query, limit=4))["ranked"]
    if name not in ranked[:4]:
        raise ValueError(f"Cannot discover {name} for {query!r}")
    tool = call("discover_tools", dict(name=name))["tool"]
    fields = tool["inputSchema"]["properties"]
    if tool["name"] != name or "glbBase64" not in fields or "checks" not in fields:
        raise ValueError("Missing grouped surface verification schema")
    if not {"name", "unit", "points", "tolerance"} <= fields["checks"]["items"]["properties"].keys():
        raise ValueError("Missing part measurement fields")
    return ranked


def measure_parts(call, model, checks, grouped):
    if grouped:
        args = dict(checks=checks, glbBase64=base64.b64encode(model).decode("ascii"))
        reports = call("verify_surfaces", args)["parts"]
    else:
        reports = [measure_glb(call, model, check) for check in checks]
    expected = {check["name"]: len(check["points"]) for check in checks}
    actual = {report["name"]: report["pointCount"] for report in reports}
    if len(expected) != len(checks) or len(actual) != len(reports) or expected != actual:
        raise ValueError("Unexpected part names or sample counts in verification")
    return reports


def check(call, model, samples):
    if "glbBase64" in samples:
        raise ValueError("Select the model by path and omit glbBase64 from samples")
    if model.suffix.lower() == ".glb":
        return measure_glb(call, model.read_bytes(), samples)
    if model.suffix.lower() != ".json":
        raise ValueError("Expected a .json scene or .glb model")
    loaded = call("load", {"scene": read_object(model)})
    samples.setdefault("ifRevision", loaded["revision"])
    return call("measure_surface_error", samples)


def pretty(value):
    return json.dumps(value, indent=2, allow_nan=False) + "\n"


def fit(call, inputs, output):
    fitted = call("fit_surface", inputs)
    report = {"pass": fitted["pass"], "report": fitted["report"]}
    if not report["pass"]:
        return report

    # The proposed part is already in scene units. Only put changes the scene.
    applied = call("put", {"part": fitted["part"], "ifRevision": fitted["revision"]})
    revision = applied["revision"]
    scene = call("export", {"format": "json", "ifRevision": revision})
    glb = call("export", {"format": "glb", "standard": False, "ifRevision": revision})

    # Measure the actual packed bytes again before saving either model.
    points = [point for row in inputs["grid"] for point in row]
    points.extend(inputs.get("checkpoints", []))
    verified = measure_glb(call, glb, {
        "name": fitted["part"]["name"], "unit": inputs.get("unit", "m"),
        "points": points, "tolerance": inputs["tolerance"], "ifRevision": revision,
    })
    report.update({"verification": verified, "pass": verified["pass"]})
    if report["pass"]:
        files = {"scene.json": scene, "model.glb": glb, "report.json": pretty(report).encode()}
        output.mkdir(parents=True, exist_ok=False)
        for name, data in files.items():
            with (output / name).open("xb") as stream:
                stream.write(data)
    return report


def main():
    parser = argparse.ArgumentParser(
        description=__doc__, epilog="Exit 0 on pass, 1 outside tolerance, 2 on error."
    )
    parser.add_argument("feta", help="Feta executable name or path")
    commands = parser.add_subparsers(dest="command", required=True)
    build = commands.add_parser("fit", help="Fit a grid and verify its packed GLB")
    build.add_argument("grid", type=Path, help="fit_surface JSON with name, unit, grid, tolerance")
    build.add_argument("-o", "--output", type=Path, required=True,
                       help="New directory for scene.json, model.glb and report.json")
    test = commands.add_parser("check", help="Measure samples against a scene or GLB")
    test.add_argument("model", type=Path, help="Existing Feta JSON scene or GLB")
    test.add_argument("samples", type=Path, help="JSON with name, unit, points, tolerance")
    args = parser.parse_args()
    try:
        with subprocess.Popen([args.feta, "mcp", "--compact"], encoding="utf-8",
                              stdin=subprocess.PIPE, stdout=subprocess.PIPE) as server:
            call = connect(server)
            if args.command == "fit":
                report = fit(call, read_object(args.grid), args.output)
            else:
                report = check(call, args.model, read_object(args.samples))
        print(pretty(report), end="")
        return 0 if report["pass"] else 1
    except (OSError, ValueError, RuntimeError, KeyError, TypeError, IndexError) as error:
        parser.error(str(error))


if __name__ == "__main__":
    raise SystemExit(main())
