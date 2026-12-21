"""Route a probe around the full travel of the Reach 04 gripper and crate."""
import argparse
from copy import deepcopy
import json
from pathlib import Path
import subprocess

EXAMPLES = Path(__file__).resolve().parents[1] / "motion"


def route(server):
    def call(name, **args):
        print(json.dumps({"op": name, "args": args}), file=server.stdin, flush=True)
        reply = json.loads(server.stdout.readline())
        if not reply["ok"]:
            raise RuntimeError(reply["error"])
        return reply["result"]

    def read(name):
        return json.loads((EXAMPLES / name).read_text(encoding="utf-8"))

    revision = call("load", scene=read("reach.json"))["revision"]
    result = call("motion_envelope", plan=read("reach-motion.json"), cell=0.02,
                  margin=0.005, parts=["Tool *"], ifRevision=revision)
    if result["revision"] != revision:
        raise RuntimeError("The assembly changed while reserving space")

    # This second layout contains only the tool keep-out and the probe.
    # The rest of the original workcell is outside this route study.
    layout = result["scene"]
    layout["name"] = "Probe crossing"
    layout["parts"].append({
        "name": "Probe", "color": "#1596F6",
        "shape": {"type": "box", "center": [0, 0.4, 0.8], "size": [0.06, 0.06, 0.06]},
    })
    layout_id = call("load", scene=layout, ifRevision=revision)["revision"]
    request = {
        "parts": ["Probe"], "waypoints": [[0, 0, -0.58]],
        "bounds": [[0, -0.3, -0.58], [0, 0, 0]],
        "clearance": 0.01, "duration": 3, "fps": 12,
    }
    planned = call("plan_motion_path", request=request, ifRevision=layout_id)
    check = call("simulate_motion", plan=planned["motion"], ifRevision=layout_id)
    if planned["route"]["direct"] or not check["report"]["pass"]:
        raise RuntimeError("Expected a checked detour under the gripper")
    # Preserve the same timing along Z for the side-by-side clearance review.
    direct = deepcopy(planned["motion"])
    for joint in direct["joints"]:
        if joint["axis"] == [0, 1, 0]:
            joint["keys"] = [[0, 0], [direct["duration"], 0]]
    return layout, planned, result["report"], direct


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("feta", type=Path)
    parser.add_argument("-o", type=Path, required=True)
    args = parser.parse_args()
    if args.o.exists():
        parser.error("Choose a new output directory")
    with subprocess.Popen([args.feta.resolve(), "serve"], stdin=subprocess.PIPE,
                          stdout=subprocess.PIPE, text=True, encoding="utf-8") as server:
        scene, plan, report, direct = route(server)
    args.o.mkdir(parents=True)
    for name, value in [("scene", scene), ("route", plan["route"]),
                        ("motion", plan["motion"]), ("envelope", report),
                        ("direct", direct)]:
        with (args.o / (name + ".json")).open("x", encoding="utf-8") as f:
            json.dump(value, f, indent=2)
            f.write("\n")
    print(f"Reserved {report['volume'] * 1000:.3f} L. Checked the detour in {args.o}.")


if __name__ == "__main__":
    main()
