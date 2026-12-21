"""Offline tool goal navigation. Supply the built Feta CLI as argv[1]."""
import json
import os
from pathlib import Path
import tempfile

from playwright.sync_api import expect, sync_playwright

from browser import run


EXAMPLES = Path(__file__).resolve().parents[2] / "examples/motion"


def fixture(root):
    spec = json.loads((EXAMPLES / "stop-detour.json").read_text(encoding="utf-8"))
    # Revisit both endpoints at different times, including a subframe stop.
    spec["goals"] = {
        "part": "slide", "point": [0, 0, 0],
        "targets": [[0, 0, .03, 0], [.33, 0, .03, 0], [2.5, 1.35, .03, 0], [3, 1.35, .03, 0]],
        "orientations": [[0, 0, 0, 1]] * 4,
    }
    (root / "request.json").write_text(json.dumps(spec), encoding="utf-8")
    run(root, "route-joints", EXAMPLES / "scene.json", "request.json", "--review", "-o", "out")


def exercise(root, page):
    errors = []
    page.on("pageerror", lambda e: errors.append(str(e)))
    page.on("request", lambda r: errors.append(r.url) if r.url.startswith("http") else None)
    page.set_content((root / "out/review.html").read_text(encoding="utf-8"))
    get = page.locator

    def stop(index, time):
        expect(get("#goal")).to_have_value(str(index))
        assert abs(float(get("#scrub").input_value()) - time) < 1e-6
        expect(get("#goalError")).to_contain_text("mm")
        expect(get("#goalError")).to_contain_text("°")
        expect(get("#goalMarker")).to_be_visible()

    expect(get("#goalBar")).to_be_visible()
    get("#closest").click()
    expect(get("#goalMarker")).to_be_hidden()
    expect(get("#goalError")).to_be_hidden()
    get("#focus").click()
    get("#previousGoal").click()
    stop(1, .33)
    stage = get("#stage").bounding_box()
    mark = get("#goalTarget").bounding_box()
    for axis, length in [("x", "width"), ("y", "height")]:
        assert stage[axis] <= mark[axis] <= stage[axis] + stage[length] - mark[length]
    get("#previousGoal").click()
    stop(0, 0)
    expect(get("#previousGoal")).to_be_disabled()
    get("#alternative").click()
    get("#goal").select_option("2")
    stop(2, 2.5)
    get("#nextGoal").click()
    stop(3, 3)
    expect(get("#nextGoal")).to_be_disabled()
    get("#fps").fill("12")
    get("#fps").press("Enter")
    expect(get("#goalBar")).to_be_hidden()
    expect(get("#goalMarker")).to_be_hidden()
    get("#undo").click()
    stop(3, 3)
    page.set_viewport_size({"width": 360, "height": 800})
    assert get("#goalBar").evaluate("bar => bar.scrollWidth <= bar.clientWidth")
    expect(get("#error")).to_be_hidden()
    assert not errors, errors


if __name__ == "__main__":
    with tempfile.TemporaryDirectory() as directory, sync_playwright() as p:
        root = Path(directory)
        fixture(root)
        browser = p.chromium.launch(
            executable_path=os.environ.get("CHROMIUM"),
            args=["--enable-unsafe-swiftshader", "--use-angle=swiftshader"],
        )
        exercise(root, browser.new_page(offline=True, viewport={"width": 1160, "height": 940}))
        browser.close()
        print("Verified tool goals, comparison, marker framing and edit invalidation.")
