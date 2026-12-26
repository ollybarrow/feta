"""Build Pippin, a push-driven winged unicorn, through a single Feta MCP session."""

import argparse
import base64
from hashlib import sha256
import json
import os
from math import pi
from pathlib import Path
import subprocess

from calibrate import export
from intake import bounds
from extend_part import bind_viewer
from fit_linkage import client
from pegasus.gait import gait
from pegasus.portrait import portrait
from pegasus.running import RADIUS, train
from pegasus.verify import verify

BRIEF = ("When I push this wheel, make all four legs walk and both wings flap. "
         "Keep the running gear and body unchanged.")


def complete(call, request, original, motion):
    # Replay the agent's decisions for this brief and this approved wheel.
    if (request["part"] != "Near rear tyre" or request["instruction"] != BRIEF
            or request["sourceSha256"] != sha256(original).hexdigest()):
        raise ValueError("Expected the reviewed rear wheel and original design")
    scene = json.loads(original)
    gait(scene["parts"], motion)
    return call("load", dict(scene=scene, ifRevision=request["revision"]))


def build(call, out):
    parts, motion = train(call)
    parts.extend(portrait())
    scene = dict(name="Pippin", version=1, parts=parts)
    rev = call("load", dict(scene=scene, ifRevision=0))["revision"]
    before = export(call, rev)
    request = bind_viewer(call, dict(scene=scene["name"], instruction=BRIEF,
                                     part="Near rear tyre", pointM=[0, .077, .019],
                                     pointSource="pickedSurface"), rev)
    result = complete(call, request, before["json"], motion)
    revision = result["revision"]
    model = export(call, revision)
    fixed = [p["name"] for p in parts]
    updated = {p["name"]: p for p in json.loads(model["json"])["parts"]}
    if any(updated.get(p["name"]) != p for p in json.loads(before["json"])["parts"]):
        raise ValueError("Approved part definition changed")
    previous = bounds(call, before["glb"], fixed)
    current = bounds(call, model["glb"], updated)
    drift = max(1000*abs(current[key]-value) for key, value in previous.items())
    if drift:
        raise ValueError(f"Approved GLB bounds moved {drift} mm")
    solids = call("inspect_geometry", dict(ifRevision=revision))["parts"]
    if len(solids) != result["parts"] or any(not p["watertight"] or p["volumeM3"] <= 0
                                            or p["topology"]["components"] != 1 for p in solids):
        raise ValueError("Expected a closed solid for every named part")
    clip, meta = call("simulate_motion", dict(plan=motion, includeModel=True, standard=True,
                                             ifRevision=revision))
    if not meta["report"]["pass"] or meta["report"]["repaired"] or meta["revision"] != revision:
        raise ValueError("The approved cycle failed its motion checks")
    metrics = verify(clip)
    summary = dict(result, approvedParts=len(fixed), lockedDriftMm=drift,
                   cycleMm=4*pi*RADIUS, **metrics)
    (out/"scene.json").write_bytes(model["json"])
    (out/"model.glb").write_bytes(model["glb"])
    (out/"Pippin.glb").write_bytes(clip)
    for name, data in [("request", request), ("motion", motion), ("report", summary)]:
        (out/f"{name}.json").write_text(json.dumps(data, indent=2)+"\n", encoding="utf-8")
    print(json.dumps(summary, indent=2))
    return clip


def simulation(out, clip, modules):
    """Bundle the verified GLB and the locally installed WebGL player for offline use."""
    src = Path(__file__).resolve().parent/"pegasus"/"show"
    js = subprocess.run([modules/".bin"/"esbuild", "--bundle", "--minify"],
                        input=(src/"sim.js").read_text(), text=True, stdout=subprocess.PIPE,
                        env={**os.environ, "NODE_PATH": str(modules)}, cwd=src, check=True)
    license_text = (modules/"three"/"LICENSE").read_text()
    html = (src/"simulation.html").read_text()
    html = html.replace("GLB_DATA", base64.b64encode(clip).decode())
    html = html.replace("/* style */", (src/"style.css").read_text())
    html = html.replace("/* bundle */", f"/*! {license_text} */\n"+js.stdout)
    (out/"Pippin.html").write_text(html, encoding="utf-8")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("feta", help="Feta executable")
    parser.add_argument("-o", "--output", type=Path, required=True)
    parser.add_argument("--modules", type=Path, help="Optional node_modules containing Three.js and esbuild")
    args = parser.parse_args()
    args.output.mkdir(parents=True)
    with subprocess.Popen([args.feta, "mcp", "--compact"], encoding="utf-8",
                          stdin=subprocess.PIPE, stdout=subprocess.PIPE) as server:
        clip = build(client(server), args.output)
    if args.modules:
        simulation(args.output, clip, args.modules.resolve())


if __name__ == "__main__":
    main()
