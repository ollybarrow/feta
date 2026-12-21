"""Optional offline Chromium round trip. Supply the built Feta CLI as argv[1]."""

import json
import os
from pathlib import Path
import subprocess
import sys
import tempfile

from playwright.sync_api import expect, sync_playwright


def run(root, *args):
    cli = str(Path(sys.argv[1]).resolve())
    result = subprocess.run(
        [cli, *args], cwd=root, capture_output=True, text=True, check=True,
        env={**os.environ, "FETA_UPDATE_CHECK": "0"},
    )
    return json.loads(result.stdout)


def fixture(root):
    model = {"version": 1, "name": "Test", "parts": [
        {"name": name, "color": "#33BBAA", "shape": {
            "type": "box", "center": [i*.25, 0, 0], "size": [.15, .15, .15],
        }} for i, name in enumerate(["Rail", "Hub", "Pointer"])
    ]}
    (root / "scene.json").write_text(json.dumps(model))
    run(root, "animate", "scene.json", "--editor", "rig.html")


def exercise(root, page):
    errors = []
    page.on("pageerror", lambda error: errors.append(str(error)))
    page.on("request", lambda r: errors.append(r.url) if r.url.startswith("http") else None)
    page.set_content((root / "rig.html").read_text(encoding="utf-8"))
    get = page.locator

    def change(field, text):
        get(field).fill(text)
        get(field).press("Enter")

    expect(get("#error")).to_be_hidden()
    expect(get("#save")).to_be_disabled()
    get("#image").click()
    expect(get("#part")).to_have_value("Hub")
    get("#hinge").click()
    change("#joint", "Turn")
    expect(get("#time")).to_have_value("1.5")
    expect(get("#pivot0")).to_have_value("250")
    get("#pick").click()
    get("#image").click()
    expect(get("#prompt")).to_be_hidden()
    assert any(abs(float(get("#pivot"+str(i)).input_value())-p) > 1 for i, p in enumerate([250, 0, 0]))
    get("#centre").click()
    change("#value", "40")
    expect(get("#resetTrace")).to_be_disabled()
    get("#trace").click()
    expect(get("#prompt")).to_be_visible()
    get("#image").click()
    expect(get("#traceDot")).to_be_visible()
    assert get("#trail").get_attribute("d").startswith("M")
    expect(get("#pivot0")).to_have_value("250")
    get("#resetTrace").click()
    expect(get("#traceDot")).to_be_hidden()
    assert get("#trail").get_attribute("d") == ""
    # Move the middle diamond across several pointer events, then undo together.
    lane = get(".lane canvas").bounding_box()
    x, y = lane["x"]+lane["width"]/2, lane["y"]+lane["height"]/2
    page.mouse.move(x, y)
    page.mouse.down()
    page.mouse.move(x+(lane["width"]-18)/6, y, steps=4)
    page.mouse.up()
    expect(get("#time")).to_have_value("2")
    get("#undo").click()
    expect(get("#time")).to_have_value("1.5")
    get("#redo").click()
    expect(get("#time")).to_have_value("2")
    get("#part").select_option("Rail")
    get("#attach").click()
    get("#part").select_option("Pointer")
    get("#slider").click()
    get("#parent").select_option("Turn")
    get("#axis").select_option("Z")
    change("#value", "25")
    trail = get("#trail").get_attribute("d")
    assert trail.startswith("M") and "L" in trail
    get("#overlays").click()
    expect(get("#gizmo")).to_be_hidden()
    get("#overlays").click()
    change("#value", "30")
    assert get("#trail").get_attribute("d") != trail
    get("#undo").click()
    assert get("#trail").get_attribute("d") == trail
    get("#next").click()
    get("#insert").click()
    get("#delete").click()
    start_time = get("#clock").text_content()
    get("#play").click()
    expect(get("#clock")).not_to_have_text(start_time, timeout=15000)
    get("#play").click()
    with page.expect_download() as data:
        get("#save").click()
    data.value.save_as(root / "motion.json")
    plan = json.loads((root / "motion.json").read_text())
    hinge, slide = plan["joints"]
    assert hinge["keys"][1] == [2, 40]
    assert set(hinge["parts"]) == {"part:Rail", "part:Hub"}
    assert slide["parent"] == "Turn" and slide["axis"] == [0, 0, 1]
    assert len(slide["keys"]) == 3 and slide["keys"][1] == [1.5, .025]
    get("#file").set_input_files(root / "scene.json")
    expect(get("#error")).to_be_visible()
    expect(get(".lane")).to_have_count(2)
    get("#file").set_input_files(root / "motion.json")
    expect(get("#error")).to_be_hidden()
    expect(get("#joint")).to_have_value("Turn")
    page.set_viewport_size({"width": 360, "height": 800})
    assert page.evaluate("document.documentElement.scrollWidth <= innerWidth")
    assert not errors, errors
    run(root, "animate", "scene.json", "motion.json", "-o", "clip")
    assert json.loads((root / "clip/report.json").read_text())["pass"]
    run(root, "pose", "clip/model.glb", "--time", "2", "-o", "posed.glb")
    assert (root / "posed.glb").read_bytes().startswith(b"glTF")


if __name__ == "__main__":
    with tempfile.TemporaryDirectory() as d, sync_playwright() as p:
        root = Path(d)
        fixture(root)
        browser = p.chromium.launch(
            executable_path=os.environ.get("CHROMIUM"),
            args=["--enable-unsafe-swiftshader", "--use-angle=swiftshader"],
        )
        exercise(root, browser.new_page(
            offline=True, accept_downloads=True, viewport={"width": 1160, "height": 940},
        ))
        browser.close()
        print("Verified 3D picking, key editing, nested joints, motion JSON and GLB replay.")
