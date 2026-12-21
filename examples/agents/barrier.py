"""Route the Reach 04 transfer over a new barrier without programming the lift."""
import argparse
import json
from pathlib import Path
import subprocess

EXAMPLES = Path(__file__).resolve().parents[1] / "motion"


def cell():
    scene = json.loads((EXAMPLES / "reach.json").read_text(encoding="utf-8"))
    plan = json.loads((EXAMPLES / "reach-motion.json").read_text(encoding="utf-8"))

    def box(name, center, size, color):
        scene["parts"].append({
            "name": "Barrier " + name, "color": color,
            "shape": {"type": "box", "center": center, "size": size},
        })

    # The guard crosses the entire radial reach of the tool at mid-swing.
    navy, yellow, steel = "#172334", "#FFBE39", "#8399AB"
    box("foot", [0, 12, 476], [168, 24, 400], navy)
    box("beam", [0, 92, 476], [96, 136, 368], steel)
    box("cap", [0, 166, 476], [106, 12, 378], yellow)
    box("panel", [0, 94, 661], [80, 102, 4], navy)
    for i in range(3):
        box(f"stripe {i}", [0, 64 + 30 * i, 664], [54, 10, 2], yellow)

    plan.update(name="Reach 04 barrier transfer", duration=6, fps=24)
    # Prescribe pick-up and delivery only. The counter-rotating wrist is driven.
    goals = {"Swivel": -180, "Extend": 0.07, "Raise": 0}
    for joint in plan["joints"]:
        if joint["id"] in goals:
            end = goals[joint["id"]]
            joint["keys"] = [[0, 0], [0.5, 0], [5.5, end], [6, end]]

    plan["checks"] = [
        {"kind": "clearance", "a": ["Tool *", "Reach *", "Lift *"], "b": ["Barrier *"],
         "min": 0.02, "probe": 0.09},
        *[c for c in plan["checks"] if c["kind"] in ("clearance", "displacement")],
    ]
    return scene, {"plan": plan, "controls": list(goals), "ease": "smooth"}


def run(server, scene, request):
    def call(name, **args):
        print(json.dumps({"op": name, "args": args}), file=server.stdin, flush=True)
        reply = json.loads(server.stdout.readline())
        if not reply["ok"]:
            raise RuntimeError(reply["error"])
        return reply["result"]

    revision = call("load", scene=scene)["revision"]
    direct = call("review_motion", plan=request["plan"], ifRevision=revision)
    if direct["report"]["clearancePass"]:
        raise RuntimeError("Expected contact on the direct transfer")
    route = call("plan_joint_path", **request, ifRevision=revision)
    if not route["report"]["pass"]:
        raise RuntimeError(route["report"])
    checked = call("simulate_motion", plan=route["motion"], ifRevision=revision)
    if not checked["report"]["pass"] or checked["revision"] != revision:
        raise RuntimeError("The planned transfer failed verification")
    return {"scene": scene, "request": request, "seed": request["plan"],
            "motion": route["motion"], "report": route["report"], "checks": checked["report"]}


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("feta", type=Path)
    parser.add_argument("-o", type=Path, required=True)
    args = parser.parse_args()
    if args.o.exists():
        parser.error("Choose a new output directory")
    with subprocess.Popen([args.feta.resolve(), "serve"], stdin=subprocess.PIPE,
                          stdout=subprocess.PIPE, text=True, encoding="utf-8") as server:
        files = run(server, *cell())
    args.o.mkdir(parents=True)
    for name, data in files.items():
        with (args.o / (name + ".json")).open("x", encoding="utf-8") as output:
            json.dump(data, output, indent=2)
            output.write("\n")
    check = files["report"]["playback"]
    nearest = check["checks"][0]["nearest"]
    gap = f'{1000 * nearest["distance"]:.2f} mm' if nearest else "beyond the probe"
    print(f'Closest sampled barrier gap {gap} across {check["samples"]} playback poses.')


if __name__ == "__main__":
    main()
