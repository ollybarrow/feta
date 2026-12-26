"""Replay the geared Pippin build and verify its printable parts and moving export."""
import argparse
import base64
from hashlib import sha256
import json
import os
from pathlib import Path
import subprocess

from calibrate import export
from extend_part import bind_viewer
from fit_linkage import client
from intake import bounds
from clockwork import assembly, chassis, drive, plates, train, wings
from clockwork.audit import audit
from clockwork.meshing import engagement
from clockwork.solids import Kit

BRIEF = ("Use this wheel and the gear train to drive four walking legs and two flapping wings. "
         "Preserve the approved chassis and drive. Give me printable parts and assembly steps.")


def complete(call, kit, request, source):
    if (request["part"] != "Near Rear wheel" or request["instruction"] != BRIEF
            or request["sourceSha256"] != sha256(source).hexdigest()):
        raise ValueError("Expected the approved running gear and selected wheel")
    chassis.legs(kit)
    wings.wings(kit)
    return call("load", dict(scene=kit.scene(), ifRevision=request["revision"]))


def build(call, out):
    outlines, gears = train.tooth_profiles(call)
    kit = Kit()
    chassis.rails(kit)
    train.gears(kit, outlines)
    wings.lift(kit)
    chassis.mount(kit)
    train.wheels(kit)
    scene = kit.scene()
    rev = call("load", dict(scene=scene, ifRevision=0))["revision"]
    before = export(call, rev)
    request = bind_viewer(call, dict(scene=scene["name"], part="Near Rear wheel",
                                     instruction=BRIEF, pointM=[0, .067, .038],
                                     pointSource="pickedSurface"), rev)
    result = complete(call, kit, request, before["json"])
    revision = result["revision"]
    model = export(call, revision)
    locked = json.loads(before["json"])["parts"]
    current = {p["name"]: p for p in json.loads(model["json"])["parts"]}
    if any(current.get(p["name"]) != p for p in locked):
        raise ValueError("An approved definition changed")
    old = bounds(call, before["glb"], [p["name"] for p in locked])
    new = bounds(call, model["glb"], current)
    drift = max(1000*abs(new[key]-v) for key, v in old.items())
    if drift:
        raise ValueError("Approved bounds moved in GLB")
    parts = call("inspect_geometry", dict(ifRevision=revision))["parts"]
    if len(parts) != result["parts"] or any(not p["watertight"] or p["volumeM3"] <= 0
                                             or p["topology"]["components"] != 1 for p in parts):
        raise ValueError("Expected closed connected parts")
    motion = drive.plan(kit)
    clip, meta = call("simulate_motion", dict(plan=motion, includeModel=True, standard=True,
                                             ifRevision=revision))
    if not meta["report"]["pass"] or meta["report"]["repaired"] or meta["revision"] != revision:
        raise ValueError("Motion checks failed")
    metrics = dict(**engagement(kit), **audit(kit, clip))
    steps = assembly.instructions(kit)
    assembly.hardware(kit, out)
    manifest = plates.pack(kit.items, out)
    summary = dict(result, approvedParts=len(locked), lockedDriftMm=drift, **metrics,
                   cycleMm=drive.PERIOD, steps=len(steps), plates=len(manifest["plates"]),
                   prints=sum(not item["stock"] for item in kit.items),
                   hardware=sum(bool(item["note"]) for item in kit.items))
    (out/"scene.json").write_bytes(model["json"])
    (out/"model.glb").write_bytes(model["glb"])
    (out/"Drive.glb").write_bytes(clip)
    for name, data in [("request", request), ("motion", motion), ("report", summary),
                       ("gears", gears), ("build", steps)]:
        (out/f"{name}.json").write_text(json.dumps(data, indent=2)+"\n", encoding="utf-8")
    (out/"assembly.txt").write_text("\n\n".join(
        f"{i}. {step['title']}\n{step['text']}" for i, step in enumerate(steps, 1))+"\n",
        encoding="utf-8")
    print(json.dumps(summary, indent=2))
    return clip, steps


def simulation(out, clip, steps, modules):
    src = Path(__file__).resolve().parent/"clockwork"/"show"
    js = subprocess.run([modules/".bin"/"esbuild", "--bundle", "--minify"],
                        input=(src/"sim.js").read_text(), text=True, stdout=subprocess.PIPE,
                        env={**os.environ, "NODE_PATH": str(modules)}, cwd=src, check=True)
    license_text = (modules/"three"/"LICENSE").read_text()
    html = (src/"simulation.html").read_text()
    html = html.replace("GLB_DATA", base64.b64encode(clip).decode())
    html = html.replace("STEPS_DATA", json.dumps(steps).replace("<", "\\u003c"))
    html = html.replace("/* style */", (src/"style.css").read_text())
    html = html.replace("/* bundle */", f"/*! {license_text} */\n"+js.stdout)
    (out/"Pippin.html").write_text(html, encoding="utf-8")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("feta", help="Feta executable")
    parser.add_argument("-o", "--output", type=Path, required=True)
    parser.add_argument("--modules", type=Path, help="Optional node_modules with Three.js and esbuild")
    args = parser.parse_args()
    args.output.mkdir(parents=True)
    with subprocess.Popen([args.feta, "mcp", "--compact"], encoding="utf-8",
                          stdin=subprocess.PIPE, stdout=subprocess.PIPE) as server:
        clip, steps = build(client(server), args.output)
    if args.modules:
        simulation(args.output, clip, steps, args.modules.resolve())


if __name__ == "__main__":
    main()
