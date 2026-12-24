"""Run with a Feta binary to check the offline pick → guarded MCP edit → GLB path."""

import json
from pathlib import Path
import subprocess
import sys

root = Path(__file__).resolve().parents[2]
sys.path.insert(0, str(root / "examples/agents"))

from extend_part import bind_viewer, extend
from fastener import STOP, rail_checks
from surface import connect, measure_parts, read_object


def rejected(action, *args):
    try:
        action(*args)
    except (ValueError, RuntimeError):
        return
    raise AssertionError("Expected rejection")


def check(call):
    scene = read_object(root / "examples/disassembly/rail.json")
    revision = call("load", dict(scene=scene))["revision"]
    ranked = call("discover_tools", dict(query="extend shank", limit=3))["ranked"]
    assert ranked[0] == "scene_extend"
    original = call("export", dict(format="json", ifRevision=revision))
    pick = dict(scene=scene["name"], part="Stop", instruction=STOP,
                pointSource="pickedSurface", pointM=[-0.042, 0.009, 0.016],
                lockParts=["Rail", "Slider"])
    rejected(bind_viewer, call, dict(pick, pointM=[0, 0, 1]), revision)
    job = bind_viewer(call, pick, revision)
    rejected(bind_viewer, call, job, revision)
    rejected(extend, call, dict(job, sourceSha256="0"*64), 5)
    rejected(extend, call, dict(job, lockParts=["Slider"]), 5)
    rejected(extend, call, dict(job, part="Rail"), 5)
    rejected(extend, call, job, -16)
    assert call("export", dict(format="json", ifRevision=revision)) == original

    files, report, source = extend(call, job, 5)
    assert source == original and report["revision"] == revision + 1
    assert report["fixedEndDriftMm"] < 0.001
    assert abs(report["packedAfterMm"] - 21) < 0.001
    before, after = [json.loads(b)["parts"] for b in (original, files["scene.json"])]
    assert [p["name"] for p, q in zip(before, after) if p != q] == ["Stop"]
    checks = measure_parts(call, files["model.glb"], rail_checks(), grouped=True)
    assert len(checks) == 3 and all(r["pass"] for r in checks)
    rejected(extend, call, job, 5)
    assert call("export", dict(format="glb", ifRevision=revision + 1)) == files["model.glb"]


if __name__ == "__main__":
    with subprocess.Popen([sys.argv[1], "mcp", "--compact"], encoding="utf-8",
                          stdin=subprocess.PIPE, stdout=subprocess.PIPE) as server:
        check(connect(server))
    print("Guarded edit, exported stop and stale replay passed")
