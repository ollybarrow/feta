"""Exercise visible 3D measurements with Playwright and a Feta binary as argv[1]."""

import json
import math
import os
from pathlib import Path
import subprocess
import sys
import tempfile

from browser import download, open_view, sync_playwright, wait
from measured_edit import set_span
from verification_browser import picked


def scene(path, shift=0):
    def box(name, centre, size):
        return dict(name=name, shape=dict(type="box", center=centre, size=size))

    path.write_text(json.dumps(dict(version=1, name="Jig", unit="mm", parts=[
        box("Rail", [0, 0, -8], [100, 34, 10]),
        box("Stop", [-36, 4, 4], [20, 24, 8]),
        box("Slider", [36, -4, 20 + shift], [20, 24, 8]),
    ])))


def visualize(source, output, *options):
    result = subprocess.run([sys.argv[1], "visualize", source, *options, "-o", output],
                            capture_output=True, check=True)
    return json.loads(result.stdout)


def verify(root, checks):
    points = root/"checks.json"
    points.write_text(json.dumps(checks))
    for shift in (0, -3):
        path = root/f"jig{shift}.json"
        scene(path, shift)
        report = visualize(path, path.with_suffix(".html"), "--checks", points)["verification"]
        assert report["pass"] == (shift == 0), report
        assert report["pointCount"] == report["partCount"] == 2
        rows = {row["name"]: row for row in report["parts"]}
        assert rows["Stop"]["pass"] and rows["Slider"]["pass"] == (shift == 0)
        for source in ("native", "packed"):
            peak = rows["Slider"][source]["maxErrorMm"]
            assert abs(peak - abs(shift)) < 0.01, peak


def keyboard(page):
    viewport = page.locator("#viewport")
    viewport.press("m")
    wait(page, "measuring && !dirty")
    viewport.press("ArrowRight")
    viewport.press("Enter")
    wait(page, "marks.length === 1 && !dirty")
    assert page.evaluate("yaw === 0 && editor.hidden && marks[0].p.name === 'Rail'")
    assert page.evaluate("marks[0].pointM[0] > 0")
    viewport.press("Escape")
    wait(page, "!measuring && station==='build' && !dirty")


def exercise(page, mobile):
    get = page.locator
    original = page.evaluate("source")
    click = page.touchscreen.tap if mobile else page.mouse.click
    page.get_by_title("Front view", exact=True).click()
    wait(page, "yaw===0 && pitch===0 && !dirty")
    if mobile:
        get("#measure").tap()
    else:
        keyboard(page)
        get("#measure").click()
    wait(page, "measuring && !dirty")
    assert get("#snap").get_attribute("aria-pressed") == "true"
    # The negative space above the rail cannot create a datum.
    hit, x, y = picked(page, [0, .028, 0])
    assert not hit
    click(x, y)
    wait(page, "!dirty")
    assert page.evaluate("!marks.length && editor.hidden")

    # Aim slightly inside each upper corner. Pick the front vertex even
    # though the back vertex of the same box projects to the same pixel.
    vertices = {"Stop": [-26, 16, 8], "Slider": [26, 8, 24]}
    for index, (name, point) in enumerate(vertices.items(), 1):
        _, x, y = picked(page, [mm/1000 for mm in point])
        click(x + (-3 if index == 1 else 3), y+3)
        wait(page, f"marks.length === {index} && !dirty")
    for selector in ("#caliper", "#saveChecks", "#requestMeasure", "#closeMeasure"):
        rect = get(selector).bounding_box()
        for axis, size in (("x", "width"), ("y", "height")):
            assert rect and 0 <= rect[axis] and rect[axis]+rect[size] <= page.viewport_size[size]+1
    assert get("#spanLabel").inner_text() == f"{math.hypot(52, -8, 16):.3f} mm"
    assert get("#components span").all_text_contents() == ["+52", "-8", "+16"]
    if not mobile:
        _, x, y = picked(page, [0, 0, 0])
        page.mouse.move(x, y)
        page.mouse.down()
        page.mouse.move(x+45, y+20)
        page.mouse.up()
        wait(page, "yaw!==0 && !dirty")
        page.mouse.wheel(0, -90)
        wait(page, "zoom>1 && !dirty")
    checks = download(page, "#saveChecks")
    assert len(checks["checks"]) == 2
    for row in checks["checks"]:
        assert row["unit"] == "mm" and row["tolerance"] == 0.1
        point, = row["points"]
        assert math.dist(point, vertices[row["name"]]) < 0.0001, point

    get("#requestMeasure").click()
    instruction = "Set this span to 65 mm"
    get("#dimensionRequest").fill(instruction)
    assert get("#caliper").evaluate("node=>node.scrollWidth <= node.clientWidth")
    assert get("#saveMeasureRequest").evaluate("""button=>{
        const area=button.getBoundingClientRect(), card=caliper.getBoundingClientRect();
        return button.scrollWidth <= button.clientWidth && area.left>=card.left
            && area.right<=card.right && area.right<=innerWidth;
    }""")
    job = download(page, "#saveMeasureRequest")
    assert job["part"] == "Slider" and set(job["lockParts"]) == {"Rail", "Stop"}
    assert job["scene"] == "Jig" and job["instruction"] == instruction
    assert job["pointSource"] == "measurement"
    data = job["measurement"]
    assert math.dist(data["deltaMm"], [52, -8, 16]) < 0.0001
    assert abs(data["distanceMm"] - math.hypot(52, -8, 16)) < 0.0001
    assert [item["name"] for item in data["points"]] == list(vertices)
    for p in data["points"]:
        assert p["kind"] == "vertex"
        assert math.dist(p["pointM"], [v/1000 for v in vertices[p["name"]]]) < 1e-7
    assert data["points"][1]["pointM"] == job["pointM"]
    get("#clearMeasure").click()
    wait(page, "!marks.length && !dirty")

    # A same-part span groups both points under one check. A click near
    # a corner with snapping off must stay on the actual triangle.
    page.get_by_title("Front view", exact=True).click()
    get("#snap").click()
    wait(page, "!dirty")
    for i, x in enumerate((-.026, -.046), 1):
        _, px, py = picked(page, [x, .016, .008])
        click(px + (-3 if i == 1 else 3), py+3)
        wait(page, f"marks.length === {i} && !dirty")
    same, = download(page, "#saveChecks")["checks"]
    assert same["name"] == "Stop" and len(same["points"]) == 2
    for x, y, z in same["points"]:
        assert -46 < x < -26 and y < 16 and abs(z-8) < 0.0001
    get("#requestMeasure").click()
    get("#dimensionRequest").fill("Set this span to 65 mm")
    same_part = download(page, "#saveMeasureRequest")
    get("#closeMeasure").click()
    wait(page, "!measuring && !dirty")
    _, x, y = picked(page, [0, 0, -.003])
    click(x, y)
    wait(page, "!editor.hidden && selected.name==='Rail'")
    assert download(page, "#saveScene") == original
    assert page.evaluate("canvas.getContext('webgl').getError()===0")
    return checks, job, same_part


def main(root):
    source, path = root/"scene.json", root/"build.html"
    scene(source)
    visualize(source, path)
    errors = []
    with sync_playwright() as pw:
        browser = pw.chromium.launch(executable_path=os.getenv("CHROMIUM"),
                                     args=["--enable-unsafe-swiftshader"])
        for mobile in (False, True):
            size = dict(width=390, height=780) if mobile else dict(width=890, height=720)
            page = browser.new_page(viewport=size, has_touch=mobile,
                                    device_scale_factor=2 if mobile else 1)
            page.set_default_timeout(90000)
            page.on("pageerror", lambda error: errors.append(str(error)))
            page.on("request", lambda r: errors.append(r.url) if r.url.startswith("http") else None)
            open_view(page, path)
            checks, job, same_part = exercise(page, mobile)
            if not mobile:
                verify(root, checks)
                set_span(root, job, same_part)
            page.close()
        browser.close()
    assert not errors, errors


if __name__ == "__main__":
    with tempfile.TemporaryDirectory() as temp:
        main(Path(temp))
