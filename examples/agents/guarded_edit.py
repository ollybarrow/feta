#!/usr/bin/env python3
"""Run a guarded repair in a private Feta session. No model files are changed."""
import json
import os
from pathlib import Path
import subprocess
import sys


def run(server):
    def request(op, **args):
        print(json.dumps({"op": op, "args": args}), file=server.stdin, flush=True)
        line = server.stdout.readline()
        if not line:
            raise RuntimeError("The Feta service exited")
        return json.loads(line)

    def call(op, **args):
        reply = request(op, **args)
        if not reply["ok"]:
            raise RuntimeError(reply["error"])
        return reply["result"]

    path = Path(__file__).resolve().parents[1] / "vision" / "panel.json"
    original = json.loads(path.read_text(encoding="utf-8"))
    rev = call("load", scene=original)["revision"]
    selection = call("select_parts", query="slider in front of the LED", ifRevision=rev)
    if selection["ambiguous"] or selection["total"] != 1:
        raise RuntimeError(selection)
    part = selection["matches"][0]["name"]
    if part != "cover":
        raise RuntimeError("Only the sliding cover may move in this example")

    visual = dict(view="front", frameWidthM=0.128, target=[0, 0, 0],
                  requiredParts=["status"], minVisibleFraction=1)
    intent = dict(id="stock", why="Keep the cover compatible with the rail slot.",
                  parts=[part, "rail.top", "rail.bottom"], tool="check_scale",
                  args=dict(part=part, expectedSize=[12, 16, 2], unit="mm"))
    # A required check can block a perfectly valid edit. Rejection leaves the
    # original revision available for an alternative solution.
    step = dict(op="edit", args=dict(name=part, changes={
        "unit": "mm", "shape": {"center": [31, -28, 9]}}))
    rejected = call("transaction", steps=[step], intents=[intent], ifRevision=rev,
                    checks=[dict(id="signal", tool="visual_review", args=visual)])
    if rejected["committed"] or rejected["pass"] or rejected["revision"] != rev:
        raise RuntimeError("Expected the 1 mm movement to fail the visibility check")
    issues = rejected["checks"][0]["result"]["issues"]
    signal = next(i for i in issues if i.get("part") == "status" and i["severity"] == "error")
    blocker = signal["primaryBlocker"]
    if blocker["name"] != part or blocker["pixels"] != 208:
        raise RuntimeError(signal)

    # The travel allowance comes from the sample panel's rail geometry.
    repair = call("repair_visual", ifRevision=rev, visual=visual, intents=[intent],
                  move=dict(part=part, axis="x", minMm=0, maxMm=11, stepMm=1),
                  checks=[dict(id="clearance", tool="detect_interference",
                               args=dict(parts=[part, "status"], clearance=0.0005))])
    if repair["status"] != "proposed":
        raise RuntimeError(repair)
    tx = repair["transaction"]["args"]
    tx["impact"] = {"artifacts": [{"name": "panel.glb"},
                                  {"name": "lamp.stl", "parts": ["status"]}]}
    trial = call("transaction", dryRun=True, **tx)
    if not trial["pass"] or trial["committed"] or trial["changedParts"] != [part]:
        raise RuntimeError(trial)
    affected = trial["impact"]["staleArtifacts"]
    if affected != ["panel.glb"]:
        raise RuntimeError(trial["impact"])

    applied = call("transaction", **tx)
    if not applied["committed"]:
        raise RuntimeError(applied)
    final_rev = applied["revision"]
    delta = call("scene_context", ifRevision=final_rev, baseline=original)
    readable = dict(id="signal", why="Operator must see the entire warning light.",
                    parts=[part, "status"], tool="visual_review", args=visual)
    report = call("review_intent", intents=[readable, intent], baseline=original,
                  ifRevision=final_rev)
    if not report["pass"] or report["summary"]["resolved"] != 1:
        raise RuntimeError(report)

    # Simulate another agent replaying the old proposal. Inspect the current
    # state using the suggested read-only call. Do not retry the stale write.
    stale = request("transaction", **tx)
    if stale["ok"] or stale["error"]["code"] != "revision_conflict":
        raise RuntimeError(stale)
    advice = stale["error"]["report"]["recovery"]["nextCall"]
    if advice["op"] != "scene_context":
        raise RuntimeError(advice)
    refreshed = call(advice["op"], **advice["args"])
    return dict(blocker=blocker, offsetMm=repair["offsetMm"],
                visiblePixels=repair["after"]["parts"][0]["visiblePixels"],
                changed=delta["parts"], regenerate=affected, checks=report["summary"],
                revision=final_rev, recoveredRevision=refreshed["revision"])


if __name__ == "__main__":
    executable = sys.argv[1] if len(sys.argv) > 1 else "feta"
    with subprocess.Popen([executable, "serve"], text=True, stdin=subprocess.PIPE,
                          stdout=subprocess.PIPE, env=dict(os.environ, FETA_UPDATE_CHECK="0")) as child:
        print(json.dumps(run(child), indent=2))
