"""Score the seated vanes against a dense design, using the original fixed camera."""

import argparse
import json
from pathlib import Path

from fit_keyholes import server
from intake_views import measure
from solid_survey import ideal
from surface import connect


def reference():
    scene = ideal()
    # Nominal seats from the control's clearance sweep, rounded out to
    # 0.01 mm. Never use fitted offsets or rendered pixels as targets.
    for part in scene["parts"]:
        if part["name"].startswith("Duct vane "):
            rise = {1: 6.12, 4: -5.11}.get(int(part["name"].split()[2]), 0)
            for ring in part["shape"]["sections"]:
                for point in ring:
                    point[1] += rise
    return scene


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("feta")
    parser.add_argument("caldera", type=Path, help="Caldera output from fit_clearance.py")
    args = parser.parse_args()
    output = args.caldera / "ideal.glb"
    if not (output.parent / "model.glb").is_file() or output.exists():
        parser.error("Expected a fresh Caldera result without ideal.glb")
    with server(args.feta) as child:
        call = connect(child)
        rev = call("load", dict(scene=reference(), ifRevision=0))["revision"]
        glb = call("export", dict(format="glb", ifRevision=rev))
    with output.open("xb") as stream:
        stream.write(glb)
    scores = measure(args.feta, args.caldera)
    print(json.dumps({name: scores[name]["iou"] for name in ("seed", "model")}))


if __name__ == "__main__":
    main()
