"""Replay a named surface gap from a placement preview. Pass a Feta binary."""

import json
import math
from pathlib import Path
import subprocess
import sys
import tempfile

AGENTS = Path(__file__).resolve().parents[2] / "examples" / "agents"
RAIL = AGENTS.parent / "disassembly" / "rail.json"
sys.path.insert(0, str(AGENTS))
from span_gap import verify_gap
sys.path.pop(0)


def request():
    # Opposite corners give a diagonal span distinct from the surface gap.
    points = [dict(name="Stop", pointM=[-.026, .017, .016], kind="vertex"),
              dict(name="Slider", pointM=[.026, -.017, .016], kind="vertex")]
    delta = [52, -34, 0]
    return dict(scene="Index rail", pointSource="measurement", part="Slider",
                pointM=points[1]["pointM"], lockParts=["Rail", "Stop"],
                measurement=dict(points=points, deltaMm=delta, distanceMm=math.hypot(*delta)),
                instruction="Move the slider horizontally and preserve its height.")


def replay(binary, root):
    job = request()

    def invoke(placement, name="failed", flags=("--from-preview",)):
        path = root / "request.json"
        path.write_text(json.dumps(dict(job, placement=placement)))
        out = root / name
        cmd = [sys.executable, "-B", AGENTS / "set_span.py", binary, RAIL, path, *flags, "-o", out]
        run = subprocess.run(cmd, capture_output=True, text=True)
        if name == "failed":
            assert run.returncode and not out.exists(), run.stdout
            return run.stderr
        assert not run.returncode, run.stderr
        summary = json.loads(run.stdout)
        report = json.loads((out / "report.json").read_bytes())
        assert all(report[k] == v for k, v in summary.items())
        assert report["pass"] and (out / "model.glb").is_file()
        return report

    def move(x, gap):
        return dict(targetDeltaMm=[x, -34, 0], surfaceGapMm=gap)

    for bad in [True, None, "15", -1, 1_000_001, math.inf, math.nan]:
        assert "surfaceGapMm" in invoke(move(15, bad))
    assert "surfaceGapMm" in invoke(dict(move(15, 15), extra=1))
    assert "Native surface gap" in invoke(move(15, 15.003))

    # An explicit scalar distance ignores the preview, as it did before.
    scalar = invoke(move(15, 15), "diagonal", ("--distance-mm", "70"))
    offsets = invoke(dict(targetDeltaMm=[15, -34, 0]), "offsets")
    for report in (scalar, offsets):
        assert report["totalToolCalls"] == 8 and "surfaceGap" not in report
    assert abs(scalar["deliveredMm"] - 70) < .1

    for target in (15, 0):
        report = invoke(move(target, target), f"gap-{target}")
        assert report["totalToolCalls"] == 10
        assert report["allToolCalls"][-2:] == ["measure_between"] * 2
        assert report["lockedParts"] == 2 and report["offsetM"][1:] == [0, 0]
        gap = report["surfaceGap"]
        assert [gap["a"], gap["b"]] == ["Stop", "Slider"]
        assert gap["targetMm"] == target and gap["deliveredMethod"] == "minimum"
        for key, tolerance in [("native", .002), ("delivered", .1)]:
            assert gap[key + "ToleranceMm"] == tolerance
            assert abs(gap[key + "Mm"] - target) <= tolerance
            assert abs(math.dist(*gap[key + "PointsMm"]) - target) <= tolerance
        assert report["deliveredMm"] > target + 10
    assert (root/"gap-15/model.glb").read_bytes() == (root/"offsets/model.glb").read_bytes()


def reject_bad_delivery():
    def simulate(source, distance):
        def call(tool, args):
            assert tool == "measure_between"
            assert (args["a"], args["b"], args["ifRevision"]) == ("Stop", "Slider", 2)
            if "glbBase64" in args:
                assert args["glbBase64"] == "Z2xi"
                size = distance
            else:
                size = .015
            return dict(units="m", points=[[0, 0, 0], [size, 0, 0]], distance=size, source=source)

        try:
            verify_gap(call, 2, "Stop", "Slider", 15, b"glb")
        except ValueError as e:
            return str(e)
        raise AssertionError("Missing GLB source or excessive delivery error must fail")

    assert "supplied GLB" in simulate("session", .015)
    assert "Delivered surface gap" in simulate("glb", .015101)


if __name__ == "__main__":
    reject_bad_delivery()
    with tempfile.TemporaryDirectory() as directory:
        replay(sys.argv[1], Path(directory))
