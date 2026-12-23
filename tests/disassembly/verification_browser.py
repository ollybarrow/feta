"""Offline surface checks. Run with Playwright and a Feta binary as argv[1]."""

import json
import math
import os
from pathlib import Path
import subprocess
import sys
import tempfile

from browser import download, open_view, sync_playwright, wait


def generate(root):
    scene, checks, output = root/"scene.json", root/"checks.json", root/"view.html"
    scene.write_text(json.dumps({"version": 1, "name": "Desk switch", "unit": "mm", "parts": [
        {"name": "Push key", "color": "#F06939",
         "shape": {"type": "box", "center": [0, 12.5, 0], "size": [36, 25, 36]}},
        {"name": "Base", "color": "#395879",
         "shape": {"type": "box", "center": [0, -10, 0], "size": [120, 20, 70]}},
    ]}))
    # Reverse scene order. Only the final point misses, 2.5 mm above the key.
    checks.write_text(json.dumps({"checks": [
        {"name": "Base", "unit": "cm", "points": [[6, -1, 0]], "tolerance": 0.01},
        {"name": "Push key", "unit": "mm", "points": [[0, 25, 0], [0, 27.5, 0]],
         "tolerance": 0.1},
    ]}))
    result = subprocess.run([sys.argv[1], "visualize", scene, "--checks", checks, "-o", output],
                            capture_output=True, check=True)
    report = json.loads(result.stdout)["verification"]
    assert "revision" not in report and report["pass"] is False
    assert report["partCount"] == 2 and report["pointCount"] == 3
    assert report["failedParts"] == 1
    base, key = report["parts"]
    assert base["name"] == "Base" and base["pass"] is True
    assert key["name"] == "Push key" and key["pass"] is False
    for source in ("native", "packed"):
        assert key[source]["outsideTolerance"] == 1
        assert math.isclose(key[source]["maxErrorMm"], 2.5, abs_tol=0.01)
    return output


def picked(page, point):
    # Project a known point with the live camera, then ask the WebGL ID pass
    # which visible mesh is actually there. Don't move the user's selection.
    return page.evaluate("""point=>{
        let pixel;
        renderer(false,0,0,false,project=>pixel=project(point));
        const hit=renderer(true,...pixel,false)?.name;
        const rect=canvas.getBoundingClientRect();
        return [hit,rect.left+pixel[0],rect.top+pixel[1]];
    }""", point)


def review(page, mobile):
    get = page.locator

    def activate(button, key="Enter"):
        if mobile:
            get(button).tap()
        else:
            get(button).press(key)
        wait(page, "!dirty")

    def shows(name):
        assert get("#toChecks").get_attribute("aria-pressed") == "true"
        assert get("#checkName").text_content().strip() == name
        assert page.evaluate("selected?.name") == name
        assert get("#checkCard").is_visible()
        for selector in ("#checkCard", "#nextCheck", "#prevCheck", "#isolateCheck", "#toChecks"):
            box = get(selector).bounding_box()
            for axis, size in (("x", "width"), ("y", "height")):
                assert box and 0 <= box[axis] and box[axis]+box[size] <= page.viewport_size[size]+1, (
                    selector, box)

    shows("Push key")
    metrics = get("#checkCard").inner_text()
    assert "2.5" in metrics and "mm" in metrics.lower(), metrics
    assert get("#isolateCheck").get_attribute("aria-pressed") == "false"
    base_point = [0.032, -0.01, 0]
    name, x, y = picked(page, base_point)
    assert name == "Base"
    if mobile:
        page.touchscreen.tap(x, y)
    else:
        page.mouse.click(x, y)
    wait(page, "!dirty")
    shows("Base")
    activate("#nextCheck")
    shows("Push key")
    activate("#isolateCheck", "Space")
    assert get("#isolateCheck").get_attribute("aria-pressed") == "true"
    assert picked(page, [0, 0.0125, 0])[0] == "Push key"
    assert picked(page, base_point)[0] != "Base"
    activate("#isolateCheck")
    assert get("#isolateCheck").get_attribute("aria-pressed") == "false"
    assert picked(page, base_point)[0] == "Base"

    activate("#nextCheck")
    shows("Base")
    assert "2.5" not in get("#checkCard").inner_text()
    activate("#prevCheck", "Space")
    shows("Push key")
    activate("#nativePeak")
    activate("#toBuild")
    assert get("#toBuild").get_attribute("aria-pressed") == "true"
    assert not get("#checkCard").is_visible()
    assert page.evaluate("selected.name") == "Push key"
    activate("#change")
    assert get("#partName").input_value() == "Push key"
    get("#request").fill("Raise the top to the measured height")
    request = download(page, "#handoff")
    assert request["pointSource"] == "measuredSurface"
    assert request["part"] == "Push key" and request["lockParts"] == ["Base"]
    evidence = request["surfaceCheck"]
    assert evidence["index"] == 1 and evidence["surface"] == "native"
    assert math.isclose(evidence["errorMm"], 2.5, abs_tol=0.01)
    assert math.isclose(request["pointM"][1], 0.025, abs_tol=1e-6)
    scene = download(page, "#saveScene")
    assert [p["name"] for p in scene["parts"]] == ["Push key", "Base"]
    assert "verification" not in scene
    activate("#dismiss")
    activate("#toChecks")
    shows("Push key")
    assert page.evaluate("canvas.getContext('webgl').getError()===0")


def main(root):
    path = generate(root)
    errors = []
    with sync_playwright() as pw:
        browser = pw.chromium.launch(executable_path=os.getenv("CHROMIUM"),
                                     args=["--enable-unsafe-swiftshader"])
        for mobile in (False, True):
            size = dict(width=390, height=780) if mobile else dict(width=890, height=720)
            page = browser.new_page(viewport=size, has_touch=mobile)
            page.on("pageerror", lambda error: errors.append(str(error)))
            page.on("request", lambda r: errors.append(r.url) if r.url.startswith("http") else None)
            open_view(page, path)
            review(page, mobile)
            page.close()
        browser.close()
    assert not errors, errors


if __name__ == "__main__":
    with tempfile.TemporaryDirectory() as temp:
        main(Path(temp))
