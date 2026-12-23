"""Replay measured change requests from measurement_browser.py through Feta's example MCP client."""

import json
import math
from pathlib import Path
import subprocess
import sys

AGENTS = Path(__file__).resolve().parents[2]/"examples"/"agents"
sys.path.insert(0, str(AGENTS))
from surface import connect, measure_parts
sys.path.pop(0)


def replay(binary, source, output):
    # Reopen the unmodified scene, apply just the resulting recipe, then
    # compare the independently emitted bytes and decoded surface checks.
    recipe = json.loads((output/"recipe.json").read_bytes())
    assert set(recipe["lockParts"]) == {"Rail", "Stop"}
    step, = recipe["steps"]
    assert step["op"] == "scene_translate" and step["args"]["parts"] == ["Slider"]
    with subprocess.Popen([binary, "mcp", "--compact"], encoding="utf-8",
                          stdin=subprocess.PIPE, stdout=subprocess.PIPE) as server:
        call = connect(server)
        revision = call("load", {"scene": json.loads(source.read_bytes())})["revision"]
        before = json.loads(call("export", dict(format="json", ifRevision=revision)))
        tx = call("transaction", dict(steps=[dict(op="model_recipe", args=recipe)],
                                      ifRevision=revision))
        assert tx["committed"] and tx["revision"] == revision+1
        assert tx["changedParts"] == ["Slider"]
        current = call("export", dict(format="json", ifRevision=revision+1))
        assert current == (output/"scene.json").read_bytes()
        assert json.loads(current)["parts"][:2] == before["parts"][:2]
        glb = call("export", dict(format="glb", ifRevision=revision+1))
        assert glb == (output/"model.glb").read_bytes()
        checks = json.loads((output/"checks.json").read_bytes())["checks"]
        result = measure_parts(call, glb, checks, grouped=True)
        assert all(row["pass"] for row in result)
        actual = {row["name"]: row["delivered"]["worst"]["closestMm"] for row in result}
        assert math.dist(actual["Stop"], [-26, 16, 8]) < .05
        expected = [a + b*65/math.hypot(52, -8, 16)
                    for a, b in zip([-26, 16, 8], [52, -8, 16])]
        assert math.dist(actual["Slider"], expected) < .05
        return result


def set_span(root, job, same_part):
    source = root/"scene.json"
    request = root/"change-request.json"
    output = root/"moved"
    binary = sys.argv[1]

    def invoke(data, path=source, out=output, distance=65):
        request.write_text(json.dumps(data))
        return subprocess.run([sys.executable, "-B", AGENTS/"set_span.py", binary, path,
                               request, "--distance-mm", str(distance), "-o", out],
                              capture_output=True, text=True)

    original = source.read_bytes()
    result = invoke(job)
    assert result.returncode == 0, result.stderr
    assert source.read_bytes() == original
    summary = json.loads(result.stdout)
    report = json.loads((output/"report.json").read_bytes())
    assert report["pass"] and all(report[k] == v for k, v in summary.items())
    assert report["part"] == "Slider" and report["lockedParts"] == 2
    assert report["anchors"] == job["measurement"]["points"]
    assert abs(report["originalMm"] - math.hypot(52, -8, 16)) < .0001
    assert report["targetMm"] == 65
    assert abs(report["nativeMm"] - 65) < .002
    assert abs(report["deliveredMm"] - 65) < .1
    assert report["allToolCalls"].count("transaction") == 1
    assert report["delivered"] == replay(binary, source, output)
    assert (output/"review.html").is_file()

    # The explicit distance controls the edit. A CLI caller must not be able
    # to silently overwrite a previous result or publish a rejected attempt.
    assert invoke(job).returncode != 0
    assert json.loads((output/"report.json").read_bytes()) == report
    failed = root/"rejected"

    def reject(message, data=job, path=source, distance=65):
        result = invoke(data, path, failed, distance)
        assert result.returncode != 0 and message in result.stderr, result.stderr
        assert not failed.exists()

    reject("Stale", path=root/"jig-3.json")
    reject("two different parts", same_part)
    reject("Lock every part", dict(job, lockParts=["Stop"]))
    reject("second measurement point", dict(job, part="Rail"))
    reject("Stored span", dict(job, measurement=dict(job["measurement"], distanceMm=65)))
    reject("positive and finite", distance=0)
    reject("positive and finite", distance="nan")
    reject("already set", distance=job["measurement"]["distanceMm"])
