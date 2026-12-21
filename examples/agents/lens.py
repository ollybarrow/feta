"""Animate the Ember 35 through Feta's JSON Lines agent interface."""
import argparse
import base64
import json
import math
from pathlib import Path
import subprocess

EXAMPLES = Path(__file__).resolve().parents[1]


def orientation(pan, tilt, roll):
    """Compose right-handed Y, X, Z turns in degrees into a glTF quaternion."""
    y, x, z = (math.radians(a) / 2 for a in (pan, tilt, roll))
    sx, sy, sz = math.sin(x), math.sin(y), math.sin(z)
    cx, cy, cz = math.cos(x), math.cos(y), math.cos(z)
    return [
        cy * sx * cz + sy * cx * sz,
        sy * cx * cz - cy * sx * sz,
        cy * cx * sz - sy * sx * cz,
        cy * cx * cz + sy * sx * sz,
    ]


def request_for(poses):
    request = json.loads((EXAMPLES / "motion/ember-pose.json").read_text())
    if poses:
        request["plan"]["name"] = "Ember 35 camera path"
        request["targets"] = []
        request["orientations"] = []
        rows = json.loads(poses.read_text())
        if not isinstance(rows, list) or not 2 <= len(rows) <= 1024:
            raise ValueError("Expected 2 to 1,024 pose rows")
        for t, x, y, z, pan, tilt, roll in rows:
            request["targets"].append([t, x / 1000, y / 1000, z / 1000])
            request["orientations"].append(orientation(pan, tilt, roll))
        request["plan"]["duration"] = request["targets"][-1][0]
    return request


def animate(server, request):
    def call(op, **args):
        message = json.dumps({"op": op, "args": args}, allow_nan=False)
        print(message, file=server.stdin, flush=True)
        reply = json.loads(server.stdout.readline())
        if not reply["ok"]:
            raise RuntimeError(reply["error"])
        return reply["result"]

    scene = json.loads((EXAMPLES / "video/camera.json").read_text())
    revision = call("load", scene=scene)["revision"]
    result = call("solve_motion", ifRevision=revision, **request)
    report = result["report"]
    if not report["pass"]:
        failure = report["samples"][-1]
        if len(report["samples"]) == report["plannedSampleCount"] and report["playback"]:
            failure = report["playback"][-1]
        raise RuntimeError(failure)
    clip = call("animate", plan=result["motion"], ifRevision=revision)
    if not clip["report"]["pass"] or clip["revision"] != revision:
        raise RuntimeError("Expected checked animation on the original scene")
    return report, result["motion"], clip


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("feta", type=Path)
    parser.add_argument("--poses", type=Path, help="JSON rows of seconds, XYZ mm, pan, tilt, roll degrees")
    parser.add_argument("-o", type=Path, required=True)
    args = parser.parse_args()
    if args.o.exists():
        parser.error("Choose a new output directory")
    request = request_for(args.poses)
    with subprocess.Popen([args.feta.resolve(), "serve"], stdin=subprocess.PIPE,
                          stdout=subprocess.PIPE, text=True, encoding="utf-8") as server:
        report, motion, clip = animate(server, request)
    data = base64.b64decode(clip["dataBase64"], validate=True)
    args.o.mkdir(parents=True)
    files = {"request": request, "report": report, "motion": motion, "checks": clip["report"]}
    for name, value in files.items():
        with (args.o / (name + ".json")).open("x", encoding="utf-8") as output:
            json.dump(value, output, indent=2)
            output.write("\n")
    with (args.o / "model.glb").open("xb") as output:
        output.write(data)
    last = report["playback"][-1]
    print(f'{last["samples"]} playback poses, peak errors '
          f'{1000 * last["maxError"]:.5f} mm and {last["maxAngleError"]:.5f} degrees')


if __name__ == "__main__":
    main()
