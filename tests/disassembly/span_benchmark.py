"""Replay the same imperfect front-view clicks on existing and Measure-enabled viewers."""

import argparse
import json
import math
import os
from pathlib import Path

from browser import download, open_view, sync_playwright, wait
from verification_browser import picked


def measure(page, model, part, width, y, z, inset, rise, output):
    open_view(page, model)
    page.locator("#toBuild").click()
    page.get_by_title("Front view", exact=True).click()
    wait(page, 'station==="build" && !dirty && yaw===0 && pitch===0')
    measuring = page.locator("#measure").count() > 0
    if measuring:
        page.locator("#measure").click()
    wait(page, "!dirty")
    pins = []
    for index, sign in enumerate((-1, 1), 1):
        _, x, sy = picked(page, [sign*width/2000, y/1000, z/1000])
        page.mouse.click(x - sign*inset, sy - rise)
        if measuring:
            wait(page, f"marks.length === {index} && !dirty")
            continue
        # Use a pair of unmodified single-point handoffs on the older viewer.
        wait(page, "!editor.hidden && !dirty")
        page.locator("#request").fill("Measure this point")
        job = download(page, "#handoff")
        assert job["part"] == part
        pins.append(job["pointM"])
        page.locator("#dismiss").click()
    if measuring:
        data = download(page, "#saveChecks")
        row, = data["checks"]
        assert row["name"] == part and row["unit"] == "mm"
        pins = [[v/1000 for v in p] for p in row["points"]]
        output.with_suffix(".json").write_text(json.dumps(data, indent=2))
    distance = math.dist(*pins)*1000
    error = abs(distance-width)
    print(part, "Measure" if measuring else "two pins", f"{distance:.6f} mm, error {error:.6f} mm")
    if measuring:
        assert error < 0.001
        assert page.evaluate("marks.every(mark => mark.kind==='vertex')")
    page.screenshot(path=output.with_suffix(".png"))


def intake(page, model, output):
    """Target matching stations on the first two right-hand Caldera vanes."""
    open_view(page, model)
    page.locator("#toBuild").click()
    page.get_by_title("Front view", exact=True).click()
    wait(page, "!dirty && !yaw && !pitch")
    page.locator("#measure").click()
    wait(page, "!dirty")
    # Repeat a fixed close-up without coupling wheel deltas to browser speed.
    _, x, y = picked(page, [.73, .154, -.1])
    page.evaluate("""([x,y])=>{
      const r=canvas.getBoundingClientRect();
      magnify(5.9);
      panX=(r.x+r.width/2-x)*zoom;
      panY=(r.y+r.height/2-y)*zoom-28;
      draw();
    }""", [x, y])
    wait(page, "!dirty")
    for index, target in enumerate(((.65185, .11405, -.11), (.65715, .1512, -.11125)), 1):
        _, x, y = picked(page, target)
        page.mouse.click(x+1, y+1)
        wait(page, f"marks.length === {index} && !dirty")
    page.mouse.move(5, 5)
    page.screenshot(path=output/"vanes.png")
    page.locator("#requestMeasure").click()
    page.locator("#dimensionRequest").fill("Set this vane pitch to 40 mm")
    job = download(page, "#saveMeasureRequest")
    data = job["measurement"]
    assert [p["name"] for p in data["points"]] == ["Duct vane 1 R", "Duct vane 2 R"]
    assert all(p["kind"] == "vertex" for p in data["points"])
    assert math.dist(data["deltaMm"], [5.3, 37.15, -1.25]) < .001
    assert len(job["lockParts"]) == 98 and "Grille surround" in job["lockParts"]
    (output/"vane-request.json").write_text(json.dumps(job, indent=2))
    print("Right vane diagonal", data["distanceMm"], "mm")
    if not page.locator("#placeB").count():
        return
    page.locator("#placeB").click()
    page.locator("#offsetY").fill("40")
    page.locator("#viewport").focus()
    page.mouse.move(5, 5)
    wait(page, "!dirty")
    page.screenshot(path=output/"positioned.png")
    request = download(page, "#placeRequest")
    x, _, z = data["deltaMm"]
    assert request["placement"]["targetDeltaMm"] == [x, 40, z]
    assert request["measurement"] == data and request["lockParts"] == job["lockParts"]
    preview = download(page, "#placeScene")
    original = page.evaluate("source")
    assert [p["name"] for p, q in zip(original["parts"], preview["parts"], strict=True)
            if p != q] == ["Duct vane 2 R"]
    (output/"position-request.json").write_text(json.dumps(request, indent=2))
    (output/"position.json").write_text(json.dumps(preview))
    print("Preview offsets", request["placement"]["targetDeltaMm"], "mm")
    if page.locator("#gapMode").count():
        solve_intake(page, output, data)


def solve_intake(page, output, data):
    # Independent task on the original scene. A nominal 23 mm section
    # height plus a 20 mm opening is a pitch guess, not a measured gap.
    page.locator("#placeReset").click()
    page.locator("#gapMode").click()
    wait(page, "placement.gap.result && !dirty")
    before = page.evaluate("placement.gap.result.mm")
    assert abs(before-13.977435) < .001
    assert page.locator("#gapY").get_attribute("aria-pressed") == "true"
    page.mouse.move(5, 5)
    page.screenshot(path=output/"gap-before.png")
    page.locator("#gapTarget").fill("20")
    page.locator("#gapApply").click()
    wait(page, "placement.ready && !dirty")
    after = page.evaluate("placement.gap.result.mm")
    assert abs(after-20) < .001
    page.mouse.move(5, 5)
    page.screenshot(path=output/"gap-after.png")
    request = download(page, "#placeRequest")
    assert request["measurement"] == data and len(request["lockParts"]) == 98
    assert request["placement"]["surfaceGapMm"] == 20
    assert request["placement"]["targetDeltaMm"][::2] == data["deltaMm"][::2]
    preview = download(page, "#placeScene")
    (output/"gap-request.json").write_text(json.dumps(request, indent=2))
    (output/"gap-scene.json").write_text(json.dumps(preview))
    print("Surface gap", before, "→", after, "mm")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("display", type=Path, help="Calibrated display review.html")
    parser.add_argument("ridge", type=Path, help="Ridge viewer.html")
    parser.add_argument("--caldera", type=Path, help="Fitted Caldera review.html with Measure")
    parser.add_argument("-o", "--output", type=Path, required=True, help="New output directory")
    args = parser.parse_args()
    args.output.mkdir(parents=True)
    with sync_playwright() as pw:
        browser = pw.chromium.launch(executable_path=os.getenv("CHROMIUM"),
                                     args=["--enable-unsafe-swiftshader"])
        for name, model, spec in [
            ("display", args.display, ("Bezel", 187.400341264, 33, 23.5, 3, 0)),
            ("ridge", args.ridge, ("wall brackets", 832, -162, 28, -2, 2)),
        ]:
            page = browser.new_page(viewport={"width": 890, "height": 720})
            measure(page, model, *spec, args.output/name)
            page.close()
        if args.caldera:
            page = browser.new_page(viewport={"width": 890, "height": 720})
            intake(page, args.caldera, args.output)
        browser.close()


if __name__ == "__main__":
    main()
