"""Retarget the Reach 04 transfer to pass under a fixed inspection head."""
import argparse
import json
from pathlib import Path
import subprocess

EXAMPLES = Path(__file__).resolve().parents[1] / "motion"


def inspection_cell():
    scene = json.loads((EXAMPLES / "reach.json").read_text(encoding="utf-8"))
    request = json.loads((EXAMPLES / "reach-ik.json").read_text(encoding="utf-8"))
    request["refine"] = True
    # These dimensions inherit the scene's millimetres. The IK request uses metres.
    def box(name, center, size, color):
        scene["parts"].append({
            "name": "Gauge " + name, "color": color,
            "shape": {"type": "box", "center": center, "size": size},
        })

    navy, steel, gold = "#213048", "#ADC4D6", "#FFC13D"
    box("foot", [0, 12, 751], [184, 24, 136], navy)
    box("column", [0, 328, 752], [76, 608, 54], steel)
    box("inset", [0, 341, 781], [42, 538, 4], navy)
    box("bridge", [0, 624, 571], [94, 54, 416], navy)
    box("hood", [0, 584, 486], [162, 40, 262], gold)
    box("sensor", [0, 558, 486], [134, 12, 218], navy)
    box("indicator", [0, 625, 358], [58, 9, 10], "#57E4D1")
    request["plan"]["checks"].append({
        "kind": "clearance", "a": ["Yaw *", "Lift *", "Reach *", "Tool *"],
        "b": ["Gauge *"], "min": 0.02, "probe": 0.075,
    })
    return scene, request


def solve(server, scene, request):
    def call(name, **args):
        print(json.dumps({"op": name, "args": args}), file=server.stdin, flush=True)
        reply = json.loads(server.stdout.readline())
        if not reply["ok"]:
            raise RuntimeError(reply["error"])
        return reply["result"]

    revision = call("load", scene=scene)["revision"]
    seed = call("review_motion", plan=request["plan"], ifRevision=revision)
    if seed["report"]["clearancePass"]:
        raise RuntimeError("Expected contact between the seed motion and the gauge")

    solution = call("solve_motion", **request, ifRevision=revision)
    if not solution["report"]["pass"]:
        raise RuntimeError(solution["report"]["samples"][-1])
    checked = call("simulate_motion", plan=solution["motion"], ifRevision=revision)
    if not checked["report"]["pass"] or checked["revision"] != revision:
        raise RuntimeError("Expected a checked transfer at the original revision")
    return {
        "scene": scene, "request": request, "seed": request["plan"],
        "motion": solution["motion"], "tracking": solution["report"], "checks": checked["report"],
    }


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("feta", type=Path)
    parser.add_argument("-o", type=Path, required=True)
    args = parser.parse_args()
    if args.o.exists():
        parser.error("Choose a new output directory")
    with subprocess.Popen([args.feta.resolve(), "serve"], stdin=subprocess.PIPE,
                          stdout=subprocess.PIPE, text=True, encoding="utf-8") as server:
        files = solve(server, *inspection_cell())
    args.o.mkdir(parents=True)
    for name, data in files.items():
        with (args.o / (name + ".json")).open("x", encoding="utf-8") as output:
            json.dump(data, output, indent=2)
            output.write("\n")
    print(f"Verified {files['tracking']['sampleCount']} poses under the gauge in {args.o}.")


if __name__ == "__main__":
    main()
