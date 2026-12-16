"""Use Feta over stdio MCP to size a cantilever. Python 3, standard library only."""
import argparse
from base64 import b64decode
import itertools
import json
from pathlib import Path
import subprocess


def run(process, output):
    ids = itertools.count(1)

    def send(method, params, notify=False):
        msg = {"jsonrpc": "2.0", "method": method, "params": params}
        if not notify:
            msg["id"] = next(ids)
        print(json.dumps(msg), file=process.stdin, flush=True)
        if notify:
            return
        response = json.loads(process.stdout.readline())
        if response.get("id") != msg["id"] or "error" in response:
            raise RuntimeError(response)
        return response["result"]

    def call(name, **arguments):
        reply = send("tools/call", {"name": name, "arguments": arguments})
        if reply.get("isError"):
            raise RuntimeError(reply["structuredContent"]["error"])
        return reply

    send("initialize", {
        "protocolVersion": "2025-11-25", "capabilities": {},
        "clientInfo": {"name": "beam-example", "version": "1"},
    })
    send("notifications/initialized", {}, notify=True)
    info = call("discover_tools")["structuredContent"]
    tools = {name for group in info["groups"].values() for name in group}
    if not {"simulate_load", "optimise_design", "transaction"} <= tools:
        raise RuntimeError("Rebuild Feta with the engineering tools enabled.")

    initial = call("transaction", ifRevision=info["revision"], steps=[{
        "op": "put", "args": {"part": {
            "name": "bar", "color": "#357FA3",
            "shape": {"type": "box", "size": [0.2, 0.004, 0.01]},
        }},
    }])["structuredContent"]
    case = {
        "part": "bar", "spanAxis": "x", "loadAxis": "y",
        "support": "fixed_min", "loads": [{"at": 1, "forceN": -10}],
        "material": "aluminum_6061_t6", "maxDeflectionMm": 1,
    }
    result = call(
        "optimise_design", ifRevision=initial["revision"], loadCase=case,
        plan={"parameters": {"depth": 0.004}, "dimensions": [
            {"part": "bar", "path": "/shape/size/1", "value": "$depth"},
        ]},
        variables={"depth": [0.004, 0.006, 0.008, 0.010]},
        objectives=[{"metric": "beam_mass_g", "direction": "min"}],
        includeScene=True,
    )["structuredContent"]
    (output / "ranking.json").write_text(json.dumps(result, indent=2))
    if not result["pass"]:
        raise RuntimeError("No candidate passed. See ranking.json.")
    # Evaluating alternatives leaves the original untouched. Adopt just the winner.
    adopted = call("load", scene=result["scene"], ifRevision=result["revision"])
    revision = adopted["structuredContent"]["revision"]
    check = call("simulate_load", ifRevision=revision, **case)["structuredContent"]
    if not check["pass"]:
        raise RuntimeError(check)
    (output / "analysis.json").write_text(json.dumps(check, indent=2))
    (output / "scene.json").write_text(json.dumps(result["scene"], indent=2))
    clip = call("export", ifRevision=revision, format="glb", standard=True)
    blob = clip["content"][0]["resource"]["blob"]
    (output / "beam.glb").write_bytes(b64decode(blob, validate=True))
    image = call("render", ifRevision=revision, size=[900, 420], samples=8)
    (output / "preview.png").write_bytes(b64decode(image["content"][0]["data"], validate=True))
    print(json.dumps({
        "depthMm": result["best"]["overrides"]["depth"] * 1000,
        "massG": check["massG"], "maxDeflectionMm": check["maxDeflectionMm"],
        "limitations": check["limits"],
    }, indent=2))


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("feta", type=Path)
    parser.add_argument("output", type=Path)
    args = parser.parse_args()
    args.output.mkdir(parents=True, exist_ok=False)
    with subprocess.Popen([args.feta.resolve(), "mcp", "--compact"], text=True,
                          stdin=subprocess.PIPE, stdout=subprocess.PIPE) as server:
        run(server, args.output)
