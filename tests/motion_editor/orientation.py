"""Check the orientation review with a fixed pivot and a moving tool frame."""

import json
import os
from pathlib import Path
import tempfile

from playwright.sync_api import expect, sync_playwright

from browser import run


def fixture(root):
    part = {"name": "Needle", "color": "#FD8541", "shape": {
        "type": "box", "size": [0.18, 0.03, 0.04], "center": [0.07, 0, 0],
    }}
    scene = {"name": "Dial", "version": 1, "parts": [part]}
    request = {
        "part": "Needle", "point": [0, 0, 0], "controls": ["Roll"],
        "targets": [[0, 0, 0, 0], [1, 0, 0, 0]],
        "orientations": [[0, 0, 0, 1], [0, 0, 0.5**0.5, 0.5**0.5]],
        "angleTolerance": 0.2, "refine": True,
        "plan": {"name": "Quarter turn", "duration": 1, "fps": 4, "joints": [{
            "id": "Roll", "kind": "hinge", "parts": ["Needle"],
            "pivot": [0, 0, 0], "axis": [0, 0, 1],
            "limits": [-110, 110], "keys": [[0, 30]],
        }]},
    }
    (root / "scene.json").write_text(json.dumps(scene))
    (root / "request.json").write_text(json.dumps(request))
    run(root, "solve-motion", "scene.json", "request.json", "--review", "-o", "out")


def exercise(root, page):
    errors = []
    page.on("pageerror", lambda e: errors.append(str(e)))
    page.on("request", lambda r: errors.append(r.url) if r.url.startswith("http") else None)
    page.set_default_timeout(120000)
    page.set_content((root / "review.html").read_text(encoding="utf-8"))
    get = page.locator
    expect(get("#error")).to_be_hidden()
    expect(get("#angleTolerance")).to_have_text("0.2°")
    expect(get("#refined")).to_contain_text("Refined angle")
    get("#seed").click()
    expect(get("#angle")).to_have_text("30°")
    get("#time").press("ArrowRight")
    get("#time").press("ArrowRight")
    expect(get("#angle")).to_have_text("15°")
    get("#worstAngle").click()
    expect(get("#clock")).to_have_text("1.000 s")
    expect(get("#angle")).to_have_text("60°")
    expect(get("#angleStatus")).to_have_text("Above limit")
    expect(get("#status")).to_have_text("Within limit")
    get("#guides").click()
    expect(get("#trails")).to_be_visible()
    seed = get("#trails").evaluate("c => c.toDataURL()")
    get("#solved").click()
    expect(get("#clock")).to_have_text("1.000 s")
    expect(get("#angleStatus")).to_have_text("Within limit")
    assert get("#trails").evaluate("c => c.toDataURL()") != seed
    get("#axes").click()
    expect(get("#trails")).to_be_hidden()
    get("#axes").click()
    get("#angleGraph").click(position={"x": 2, "y": 5})
    expect(get("#time")).to_have_value("0")
    get("#worstAngle").click()
    i = int(get("#time").input_value())
    report = json.loads((root / "report.json").read_text(encoding="utf-8"))
    assert report["samples"][i]["angleError"] == report["maxAngleError"]
    page.set_viewport_size({"width": 360, "height": 800})
    get("#fit").click()
    assert page.evaluate("document.documentElement.scrollWidth <= innerWidth")
    assert not errors, errors


if __name__ == "__main__":
    with tempfile.TemporaryDirectory() as directory, sync_playwright() as p:
        root = Path(directory)
        fixture(root)
        browser = p.chromium.launch(
            executable_path=os.environ.get("CHROMIUM"),
            args=["--enable-unsafe-swiftshader", "--use-angle=swiftshader"],
        )
        exercise(root / "out", browser.new_page(offline=True, viewport={"width": 1120, "height": 780}))
        browser.close()
        print("Verified angular tracking, pose axes, timeline comparison and peak jumps.")
