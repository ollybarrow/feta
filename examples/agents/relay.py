"""Move a crate to three stations using only timed tool positions and rotations."""
import argparse
import json
from math import sqrt
from pathlib import Path
import subprocess

MOTION = Path(__file__).resolve().parents[1] / "motion"


def cell(goals):
    scene = json.loads((MOTION / "reach.json").read_text(encoding="utf-8"))
    plan = json.loads((MOTION / "reach-motion.json").read_text(encoding="utf-8"))
    scene["name"] = "Relay 03"

    def add(name, shape, color):
        scene["parts"].append({"name": name, "shape": shape, "color": color})

    def guard(side, layer, start, end, width, length, color):
        # Local u runs across the arm's swing, v along the radius.
        def rim(y):
            a, b = width / 2, length / 2
            # Keep the outward winding when mirroring the loft across X.
            corners = [(-a, -b), (a, -b), (a, b), (-a, b)]
            if side > 0:
                corners.reverse()
            return [[side * (465 + v + u) / sqrt(2), y, (465 + v - u) / sqrt(2)]
                    for u, v in corners]

        add(("Guard east " if side > 0 else "Guard west ") + layer,
            {"type": "section_loft", "sections": [rim(start), rim(end)], "flat_sides": True},
            color)

    for side in (1, -1):
        guard(side, "foot", 0, 22, 110, 350, "#172334")
        guard(side, "shield", 22, 142, 76, 318, "#627894")
        guard(side, "band", 142, 149, 80, 324, "#202B3F")
        guard(side, "cap", 149, 163, 88, 332, "#FFBE39")

    # A low scanner occupies the space between the two guards.
    for name, y, size, color in [
        ("foot", 17, [220, 34, 250], "#172334"),
        ("ring", 39, [216, 10, 246], "#54DDDA"),
        ("platform", 60, [202, 32, 236], "#354C68"),
        ("window", 77, [148, 2, 160], "#60EDE1"),
    ]:
        add("Scan " + name, {"type": "box", "size": size, "center": [0, y, 535]}, color)

    plan.update(name=scene["name"], duration=8, fps=18)
    for joint in plan["joints"]:
        if "keys" in joint:
            joint["keys"] = [[0, 0]]
    plan["checks"] = [
        {"kind": "clearance", "a": ["Tool *", "Reach *", "Lift *"],
         "b": ["Guard *"], "min": 0.02, "probe": 0.09},
        {"kind": "clearance", "a": ["Tool crate"],
         "b": ["Feed platform", "Dock platform", "Scan *"], "min": 0.008, "probe": 0.04},
        *[check for check in plan["checks"] if check["kind"] == "displacement"],
    ]
    return scene, {"plan": plan, "controls": ["Swivel", "Extend", "Raise"],
                   "goals": json.loads(goals.read_text(encoding="utf-8")), "ease": "smooth"}


def run(server, scene, request):
    def call(name, **args):
        print(json.dumps({"op": name, "args": args}), file=server.stdin, flush=True)
        result = json.loads(server.stdout.readline())
        if not result["ok"]:
            raise RuntimeError(result["error"])
        return result["result"]

    revision = call("load", scene=scene)["revision"]
    path = call("plan_joint_path", **request, ifRevision=revision)
    report = path["report"]
    if not report["pass"]:
        raise RuntimeError(report)
    checked = call("simulate_motion", plan=path["motion"], ifRevision=revision)
    if checked["revision"] != revision or not checked["report"]["pass"]:
        raise RuntimeError(checked)
    for sample in report["goals"]["samples"]:
        arrival = sample.get("scheduledTime", sample["time"])
        label = f'{arrival:4.1f} s   {sample["error"] * 1000:.5f} mm'
        if "angleError" in sample:
            label += f'   {sample["angleError"]:.5f} deg'
        print(label)
    if "timing" in report:
        timing = report["timing"]
        print(f'Duration {timing["requestedDuration"]:.3f} s -> {timing["duration"]:.3f} s')
        for axis in timing["joints"]:
            unit = "deg" if axis["kind"] == "hinge" else "m"
            print(f'{axis["id"]}   {axis["peakSpeed"]:.4f} {unit}/s   '
                  f'{axis["peakAcceleration"]:.4f} {unit}/s²')
    return {"motion": path["motion"], "report": report, "checks": checked["report"]}


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("feta", type=Path)
    parser.add_argument("--goals", type=Path, default=MOTION / "relay-goals.json")
    parser.add_argument("--timing", type=Path, help="Timing object with mode and joint limits")
    parser.add_argument("-o", type=Path, required=True)
    args = parser.parse_args()
    if args.o.exists():
        parser.error("Choose a new output directory")
    scene, request = cell(args.goals)
    if args.timing:
        request["timing"] = json.loads(args.timing.read_text(encoding="utf-8"))
    with subprocess.Popen([args.feta.resolve(), "serve"], stdin=subprocess.PIPE,
                          stdout=subprocess.PIPE, text=True, encoding="utf-8") as server:
        files = run(server, scene, request)
    args.o.mkdir(parents=True)
    for name, data in dict(scene=scene, request=request, **files).items():
        with (args.o / (name + ".json")).open("x", encoding="utf-8") as output:
            json.dump(data, output, indent=2)
            output.write("\n")


if __name__ == "__main__":
    main()
