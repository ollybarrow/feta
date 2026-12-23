"""Preview a signed XYZ move on a rail and replay the downloaded request through MCP."""

import json
import math
import os
from pathlib import Path
import subprocess
import sys
import tempfile

from browser import download, open_view, sync_playwright, wait
from verification_browser import picked

RAIL = Path("examples/disassembly/rail.json")


def replay(binary, root, scene, job):
    request = root/"change-request.json"
    request.write_text(json.dumps(job))
    moved = root/"moved"
    command = [sys.executable, "-B", "examples/agents/set_span.py", binary, RAIL,
               request, "--from-preview", "-o"]
    result = subprocess.run([*command, moved], capture_output=True, text=True)
    assert result.returncode == 0, result.stderr
    summary = json.loads(result.stdout)
    assert summary["part"] == "Slider" and summary["lockedParts"] == 2
    assert summary["targetDeltaMm"] == job["placement"]["targetDeltaMm"]
    assert math.dist(summary["nativeDeltaMm"], [70, -34, 0]) < .002
    assert math.dist(summary["deliveredDeltaMm"], [70, -34, 0]) < .1
    assert summary["offsetM"][1:] == [0, 0]
    assert json.loads((moved/"scene.json").read_bytes()) == scene

    # Independently rebuild the saved native scene, with no request or recipe.
    path, glb = root/"preview.json", root/"preview.glb"
    path.write_text(json.dumps(scene))
    subprocess.run([binary, "build", path, "-o", glb], check=True, capture_output=True)
    assert glb.read_bytes() == (moved/"model.glb").read_bytes()

    failed = root/"rejected"
    for invalid in (None, {"targetDeltaMm": [70, 1]}, {"targetDeltaMm": [70, False, 0]},
                    {"targetDeltaMm": [70, 0, 1_000_001]},
                    {"targetDeltaMm": job["measurement"]["deltaMm"]}):
        request.write_text(json.dumps(dict(job, placement=invalid)))
        bad = subprocess.run([*command, failed], capture_output=True, text=True)
        assert bad.returncode != 0 and not failed.exists()


def drag_x(page, mobile):
    get = page.locator
    assert get("#handleX").is_visible() and get("#handleY").is_visible()
    assert not get("#handleZ").is_visible()
    box = get("#handleX").bounding_box()
    x, y = (box["x"]+box["width"]/2, box["y"]+box["height"]/2)
    if mobile:
        touch = page.context.new_cdp_session(page)
        for action, dx in (("touchStart", 0), ("touchMove", 24), ("touchEnd", None)):
            touch.send("Input.dispatchTouchEvent", {
                "type": action, "touchPoints": [] if dx is None else [{"x": x+dx, "y": y}]
            })
        touch.detach()
    else:
        page.mouse.move(x, y)
        page.mouse.down()
        page.mouse.move(x+24, y+5, steps=3)
        page.mouse.up()
    wait(page, "!dirty")
    assert float(get("#offsetX").input_value()) > 52
    assert page.evaluate("!yaw && !pitch && !panX && !panY")
    assert page.evaluate("lookup.get('Slider').moved[0] > lookup.get('Slider').center[0]")


def exercise(page, mobile):
    get = page.locator
    original = page.evaluate("source")
    click = page.touchscreen.tap if mobile else page.mouse.click

    def activate(selector):
        get(selector).tap() if mobile else get(selector).click()
        wait(page, "!dirty")

    def disabled():
        assert get("#placeScene").is_disabled() and get("#placeRequest").is_disabled()

    def measure(corners):
        for i, (x, y, dx, dy) in enumerate(corners, 1):
            _, px, py = picked(page, [x/1000, y/1000, .016])
            click(px+dx, py+dy)
            wait(page, f"marks.length === {i} && !dirty")

    # The two selected corners are at different heights. Set only the
    # opening along X, preserving the full unrounded Y and Z differences.
    page.get_by_title("Front view", exact=True).click()
    wait(page, "!yaw && !pitch && !dirty")
    activate("#measure")
    start = (-26, 17, -2, 2)
    measure([start, (26, -17, 2, -2)])
    initial = page.evaluate("measurement()")
    assert math.dist(initial["deltaMm"], [52, -34, 0]) < .001
    activate("#placeB")
    assert get("#placement").is_visible() and not get("#caliper").is_visible()
    assert get("#placement").evaluate("""el=>{
        const r=el.getBoundingClientRect();
        return r.left>=0 && r.right<=innerWidth && r.bottom<=innerHeight && el.scrollWidth<=el.clientWidth;
    }""")
    disabled()
    drag_x(page, mobile)
    activate("#placeReset")
    disabled()
    activate("#placeAlign")
    assert all(float(get("#offset"+axis).input_value()) == 0 for axis in "XYZ")
    activate("#placeReset")
    x = get("#offsetX")
    x.fill("")
    disabled()
    x.fill("1000001")
    disabled()
    x.fill("70.0004")
    activate("#placeBefore")
    activate("#placeBefore")
    assert x.input_value() == "70.0004"
    x.fill("70")
    wait(page, "!dirty")

    def check_pose(moved):
        # Probe actual visible fragments on the front faces. Reusing the
        # original pick buffer would report the slider at the wrong end.
        left = picked(page, [.032, .011, .016])[0]
        right = picked(page, [.054, .011, .016])[0]
        assert (left, right) == (("Rail", "Slider") if moved else ("Slider", "Rail"))

    check_pose(True)
    activate("#placeBefore")
    check_pose(False)
    activate("#placeBefore")
    check_pose(True)
    if not mobile:
        page.mouse.move(*picked(page, [0, .011, 0])[1:])
        page.mouse.down()
        page.mouse.move(*picked(page, [.017, .017, 0])[1:])
        page.mouse.up()
        wait(page, "yaw !== 0 && !dirty")
    scene = download(page, "#placeScene")
    job = download(page, "#placeRequest")
    assert job["measurement"] == initial and set(job["lockParts"]) == {"Rail", "Stop"}
    assert job["placement"]["targetDeltaMm"] == [70, *initial["deltaMm"][1:]]
    assert scene["parts"][:2] == original["parts"][:2]
    shape = scene["parts"][2]["shape"]
    assert shape["type"] == "profile_extrusion"
    assert math.dist(shape["origin"], [.018, 0, 0]) < 1e-7
    assert page.evaluate("source") == original
    if mobile:
        page.set_viewport_size(dict(width=720, height=390))
        wait(page, "canvas.width === 720 * devicePixelRatio && !dirty")
        handle = get("#handleX").bounding_box()
        assert handle["y"] + handle["height"] < get("#placement").bounding_box()["y"]
        page.set_viewport_size(dict(width=390, height=780))
        wait(page, "canvas.width === 390 * devicePixelRatio && !dirty")
        activate("#placeBack")
    else:
        page.keyboard.press("Escape")
    wait(page, "!dirty && !caliper.hidden && marks.length===2")
    assert page.evaluate("measurement()") == initial
    page.get_by_title("Front view", exact=True).click()
    wait(page, "!dirty")
    check_pose(False)
    activate("#clearMeasure")
    measure([start, (-26, -17, -2, -2)])
    assert not get("#placeB").is_visible() or get("#placeB").is_disabled()
    assert page.evaluate("canvas.getContext('webgl').getError()===0")
    return scene, job


def main(binary, root):
    path = root/"build.html"
    subprocess.run([binary, "visualize", RAIL, "-o", path], check=True, capture_output=True)
    errors = []
    with sync_playwright() as pw:
        browser = pw.chromium.launch(executable_path=os.getenv("CHROMIUM"),
                                     args=["--enable-unsafe-swiftshader"])
        for mobile in (False, True):
            size = dict(width=390, height=780) if mobile else dict(width=890, height=720)
            page = browser.new_page(viewport=size, has_touch=mobile,
                                    device_scale_factor=2 if mobile else 1)
            page.on("pageerror", lambda e: errors.append(str(e)))
            page.on("request", lambda r: errors.append(r.url) if r.url.startswith("http") else None)
            open_view(page, path)
            scene, job = exercise(page, mobile)
            if not mobile:
                replay(binary, root, scene, job)
            page.close()
        browser.close()
    assert not errors, errors


if __name__ == "__main__":
    with tempfile.TemporaryDirectory() as temp:
        main(sys.argv[1], Path(temp))
