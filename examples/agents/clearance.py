"""Size a bore, design a five-hole gauge and arrange four copies via Feta MCP."""
import argparse
import itertools
import json
from pathlib import Path
import subprocess


def design(server):
    ids = itertools.count(1)

    def send(method, params, notify=False):
        request = {"jsonrpc": "2.0", "method": method, "params": params}
        if not notify:
            request["id"] = next(ids)
        print(json.dumps(request), file=server.stdin, flush=True)
        if notify:
            return
        response = json.loads(server.stdout.readline())
        if response.get("id") != request["id"] or "error" in response:
            raise RuntimeError(response)
        return response["result"]

    def call(tool, **arguments):
        result = send("tools/call", {"name": tool, "arguments": arguments})
        if result.get("isError"):
            raise RuntimeError(result["structuredContent"]["error"])
        return result["structuredContent"]

    send("initialize", {
        "protocolVersion": "2025-11-25", "capabilities": {},
        "clientInfo": {"name": "clearance-example", "version": "1"},
    })
    send("notifications/initialized", {}, notify=True)
    info = call("discover_tools", group="print_design", details=True)
    read_only = {item["name"] for item in info["groups"]["print_design"] if item["readOnly"]}

    def evaluate(operation, **inputs):
        if operation not in read_only:
            raise RuntimeError(f"Missing read-only operation {operation}")
        schema = call("tool_schema", name=operation)
        if set(schema["required"]) != set(inputs):
            raise RuntimeError(f"Check arguments for {operation} against {schema}")
        return call("call_tool", name=operation, arguments=dict(inputs, ifRevision=info["revision"]))

    # Example dimensional errors measured on a particular material and printer.
    fit = evaluate("print_fit_allowance", shaftMm=8, minGapMm=0.2,
                   shaftBiasMm=0.04, holeBiasMm=-0.08,
                   shaftToleranceMm=0.05, holeToleranceMm=0.05)
    bore = round(fit["holeCadMm"], 3)
    gauge = evaluate("print_hole_gauge", startMm=round(bore - 0.2, 3),
                     stepMm=0.1, samples=5, webMm=2, thicknessMm=3)
    width, _, depth = gauge["sizeMm"]  # The bed is XZ in Feta CAD.
    layout = evaluate("print_bed_layout", bedWidthMm=220, bedDepthMm=220,
                      widthMm=width, depthMm=depth, marginMm=5, gapMm=4, copies=4)
    return {"boreMm": bore, "samples": gauge["samples"], "layout": layout,
            "design": gauge["design"]}


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("feta", type=Path)
    parser.add_argument("--save", type=Path, help="New path for the editable CAD JSON")
    args = parser.parse_args()
    with subprocess.Popen([args.feta.resolve(), "mcp", "--discover"], text=True,
                          stdin=subprocess.PIPE, stdout=subprocess.PIPE) as process:
        result = design(process)
    if args.save:
        with args.save.open("x", encoding="utf-8") as output:
            json.dump(result["design"], output, indent=2)
            output.write("\n")
    print(json.dumps(result, indent=2))
