"""Measure Caldera's right intake in a held-out three-quarter view. Requires Pillow."""

import argparse
import json
from pathlib import Path
import subprocess

from PIL import Image


SIZE = (640, 448)
VANES = [f"Duct vane {i} R" for i in range(1, 5)]
MODELS = ("seed", "model", "ideal")


def render(feta, output, name, storyboard):
    folder = storyboard.parent / name
    masks = [arg for part in VANES for arg in ("--mask", part)]
    subprocess.run([feta, "video", output / f"{name}.glb", "--storyboard", storyboard,
                    "--frame", "0", *masks, "--passes", folder],
                   check=True, stdout=subprocess.DEVNULL)
    frame, = json.loads((folder / "manifest.json").read_bytes())["frames"]
    visible = {part["name"] for part in frame["parts"] if part["pixels"]}
    if set(frame["mask"]) != set(VANES) or not visible.issuperset(VANES):
        raise ValueError(f"{name}: all four right intake vanes must be visible")

    path = folder / frame["dir"]
    with Image.open(path / "mask.png") as mask:
        if mask.size != SIZE or mask.mode != "L":
            raise ValueError(f"{name}: unexpected mask format")
        box = mask.getbbox()
        if not box or min(box[:2]) == 0 or box[2] == mask.width or box[3] == mask.height:
            raise ValueError(f"{name}: empty or clipped vane mask")
        pixels = {i for i, value in enumerate(mask.tobytes()) if value}
    if len(pixels) != frame["maskPixels"]:
        raise ValueError(f"{name}: inconsistent mask pixel count")
    relative = path.relative_to(output)
    details = {"beauty": (relative / "beauty.png").as_posix(),
               "mask": (relative / "mask.png").as_posix(),
               "boundsPx": box, "pixels": len(pixels)}
    return frame["camera"], pixels, details


def measure(feta, output):
    for name in MODELS:
        file = output / f"{name}.glb"
        if not file.is_file():
            raise ValueError(f"Missing {file}. Run intake.py first.")
    summary = output / "views.json"
    if summary.exists():
        raise ValueError(f"{summary} already exists. Choose a fresh intake output.")

    # Anchor to an unchanged lamp. Reframing each view around the edited vanes
    # would conceal translation and scale errors.
    pose = [32, 14, 0.64]
    shot = {"frames": 1, "focus": "Projector mask R", "anchor": [0.55, 0.20],
            "from": pose, "to": pose}
    storyboard = output / "views" / "board.json"
    storyboard.parent.mkdir(exist_ok=False)
    storyboard.write_text(json.dumps({"fps": 10, "size": SIZE, "shots": [shot]}) + "\n",
                          encoding="utf-8")

    views, masks = {}, {}
    camera = None
    for name in MODELS:
        current, masks[name], views[name] = render(feta, output, name, storyboard)
        if camera is not None and current != camera:
            raise ValueError(f"{name}: camera changed between renders")
        camera = current

    # Compare visible pixels at their original locations, without fitting or rescaling.
    reference = masks["ideal"]
    for name in ("seed", "model"):
        pixels = masks[name]
        views[name].update(iou=len(pixels & reference) / len(pixels | reference),
                           missingPixels=len(reference - pixels), extraPixels=len(pixels - reference))
    report = {"size": SIZE, "camera": camera, "parts": VANES, "views": views}
    with summary.open("x", encoding="utf-8") as stream:
        stream.write(json.dumps(report, indent=2, allow_nan=False) + "\n")
    return views


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("feta", help="Feta executable name or path")
    parser.add_argument("output", type=Path, help="Existing intake.py output without views")
    args = parser.parse_args()
    try:
        views = measure(args.feta, args.output)
    except (ValueError, OSError, subprocess.CalledProcessError) as error:
        parser.error(str(error))
    print(json.dumps({"seedIoU": views["seed"]["iou"], "modelIoU": views["model"]["iou"]}))


if __name__ == "__main__":
    main()
