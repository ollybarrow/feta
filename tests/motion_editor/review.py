"""Optional offline clearance review. Supply the built Feta CLI as argv[1]."""

import json
import os
from pathlib import Path
import tempfile

from playwright.sync_api import expect, sync_playwright

from browser import run


EXAMPLES = Path(__file__).resolve().parents[2] / "examples/motion"
SCENE = EXAMPLES / "passage.json"


def read(path):
    return json.loads(path.read_text(encoding="utf-8"))


def exercise(root, page):
    run(root, "review-motion", SCENE, EXAMPLES / "passage-blocked.json",
        "--compare", EXAMPLES / "passage-clear.json", "--substeps", "2", "-o", "review")
    review = root / "review"
    blocked = read(review / "report.json")
    clear = read(review / "comparison.json")
    assert not blocked["clearancePass"] and clear["clearancePass"]

    errors = []
    page.on("pageerror", lambda error: errors.append(str(error)))
    page.on("request", lambda r: errors.append(r.url) if r.url.startswith("http") else None)
    page.set_content((review / "review.html").read_text(encoding="utf-8"))
    get = page.locator

    def closest(report):
        track = report["tracks"][0]
        index = track["closestIndex"]
        assert abs(float(get("#scrub").input_value()) - report["times"][index]) < 1e-6
        expect(get("#witness")).to_be_visible()

    expect(get("#error")).to_be_hidden()
    expect(get("#review")).to_be_visible()
    expect(get("#original")).to_have_attribute("aria-pressed", "true")
    expect(get("#gap")).to_contain_text("Contact")
    closest(blocked)

    # Both ends of the transfer lie outside the probe. Neither should show
    # the contact marker from the initial pose.
    chart = get("#clearanceChart")
    chart.scroll_into_view_if_needed()
    box = chart.bounding_box()
    x, y = box["x"] + 2, box["y"] + box["height"] / 2
    page.mouse.move(x, y)
    page.mouse.down()
    assert float(get("#scrub").input_value()) == 0
    expect(get("#witness")).to_be_hidden()
    page.mouse.move(x + box["width"] - 4, y, steps=5)
    page.mouse.up()
    assert float(get("#scrub").input_value()) == blocked["duration"]
    expect(get("#witness")).to_be_hidden()
    get("#closest").click()
    closest(blocked)

    get("#alternative").click()
    expect(get("#alternative")).to_have_attribute("aria-pressed", "true")
    expect(get("#original")).to_have_attribute("aria-pressed", "false")
    chart.click(position={"x": 2, "y": 15})
    get("#closest").click()
    closest(clear)
    expect(get("#gap")).to_contain_text("mm")

    # An edit invalidates the native measurements. Undo restores their pose.
    get("#fps").fill("24" if get("#fps").input_value() != "24" else "12")
    get("#fps").press("Enter")
    expect(get("#stale")).to_be_visible()
    expect(get("#witness")).to_be_hidden()
    get("#undo").click()
    expect(get("#stale")).to_be_hidden()
    closest(clear)
    with page.expect_download() as data:
        get("#save").click()
    exported = root / "motion.json"
    data.value.save_as(exported)
    assert read(exported) == read(review / "alternative.json")
    assert read(exported)["checks"] == read(EXAMPLES / "passage-blocked.json")["checks"]

    page.set_viewport_size({"width": 360, "height": 800})
    get("#original").click()
    expect(get("#original")).to_have_attribute("aria-pressed", "true")
    expect(get("#alternative")).to_have_attribute("aria-pressed", "false")
    chart.click(position={"x": 2, "y": 15})
    get("#closest").click()
    closest(blocked)
    assert page.evaluate("document.documentElement.scrollWidth <= innerWidth")
    expect(get("#error")).to_be_hidden()
    assert not errors, errors

    run(root, "animate", SCENE, exported, "-o", "clip")
    assert read(root / "clip/report.json")["pass"]
    assert (root / "clip/model.glb").read_bytes().startswith(b"glTF")


def compare_checks(root, page):
    parts = [{"name": name, "shape": {"type": "box", "size": [.1, .1, .1], "center": center}}
             for name, center in [("Box", [0, 0, 0]), ("X", [.5, 0, 0]), ("Y", [0, .5, 0])]]
    (root / "scene.json").write_text(json.dumps({"version": 1, "name": "Fork", "parts": parts}))
    for name, axis in [("x", [1, 0, 0]), ("y", [0, 1, 0])]:
        plan = {"name": name, "fps": 1, "duration": 1, "joints": [
            {"id": "Slide", "kind": "slider", "parts": ["Box"], "axis": axis, "keys": [[0, 0], [1, 1]]}
        ], "checks": [{"kind": "clearance", "a": ["Box"], "b": [stop], "min": 0} for stop in "XY"]}
        (root / (name + ".json")).write_text(json.dumps(plan))
    run(root, "review-motion", "scene.json", "x.json", "--compare", "y.json", "--substeps", "2", "-o", "both")
    page.set_content((root / "both/review.html").read_text())
    get = page.locator
    get("#alternative").click()
    expect(get("#verdict")).to_contain_text("pass")
    expect(get("#overall")).to_contain_text("1 of 2 clearance checks failed")
    expect(get("#witness")).to_be_hidden()
    get("#track").select_option(index=1)
    expect(get("#gap")).to_contain_text("Contact")
    expect(get("#pair")).to_contain_text("Y")
    expect(get("#witness")).to_be_visible()
    get("#clearanceChart").press("ArrowRight")
    expect(get("#witness")).to_be_hidden()
    get("#before").click()
    expect(get("#witness")).to_be_visible()
    get("#scrub").evaluate("s => { s.value=0.51; s.dispatchEvent(new Event('input')) }")
    assert float(get("#scrub").input_value()) == .5
    get("#focus").click()
    get("#fit").click()
    expect(get("#error")).to_be_hidden()


if __name__ == "__main__":
    with tempfile.TemporaryDirectory() as directory, sync_playwright() as p:
        browser = p.chromium.launch(
            executable_path=os.environ.get("CHROMIUM"),
            args=["--enable-unsafe-swiftshader", "--use-angle=swiftshader"],
        )
        exercise(Path(directory), browser.new_page(
            offline=True, accept_downloads=True, viewport={"width": 1160, "height": 940},
        ))
        compare_checks(Path(directory), browser.new_page(offline=True))
        browser.close()
        print("Verified contact scrubbing, plan comparison, edit invalidation and GLB replay.")
