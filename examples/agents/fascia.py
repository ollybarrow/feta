"""Compare linear facets and a fitted nose using identical design stations."""
import argparse
import json
from pathlib import Path

from fascia import BROW, brow, scene
from fascia.geometry import mesh


def generate():
    grid = [[brow(i/4, j/3) for i in range(-4, 5)] for j in range(4)]
    survey = [[brow(i/8, j/8) for i in range(-8, 9)] for j in range(9)]
    # Evaluate the design directly halfway between dense subdivisions. None of
    # these reference locations are input stations or read back from the model.
    witnesses = [brow((i+.5)/128-1, (j+.5)/48) for j in range(48) for i in range(256)]
    refined = dict(type="spline_surface", grid=grid, tolerance=.2)
    return {
        "scene": scene(refined),
        "coarse": scene(mesh(grid)),
        "check": dict(name=BROW, unit="mm", tolerance=.3, points=witnesses),
        "fit": dict(name=BROW, unit="mm", tolerance=.3, grid=survey, checkpoints=witnesses),
    }


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("-o", type=Path, required=True, help="New output directory")
    args = parser.parse_args()
    if args.o.exists():
        parser.error("Choose a new output directory")
    data = generate()
    args.o.mkdir(parents=True)
    for name, contents in data.items():
        with (args.o / (name+".json")).open("x", encoding="utf-8") as output:
            json.dump(contents, output, separators=(",", ":"), allow_nan=False)
            output.write("\n")


if __name__ == "__main__":
    main()
