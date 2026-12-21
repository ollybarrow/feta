"""Optional end-to-end test with Python Playwright, Chromium and a built CLI."""

import json
import os
from pathlib import Path
import subprocess
import sys
import tempfile

from playwright.sync_api import expect, sync_playwright


def video(root, *flags):
    result = subprocess.run(
        [str(Path(sys.argv[1]).resolve()), "video", "model.json", *flags],
        cwd=root, check=True, capture_output=True, text=True,
        env={**os.environ, "FETA_UPDATE_CHECK": "0"},
    )
    return json.loads(result.stdout)


def fixture(root):
    scene = {"version": 1, "name": "Controls", "parts": [
        {"name": "Panel", "color": "#112233",
         "shape": {"type": "box", "size": [1, 0.5, 0.1]}},
        {"name": "Button", "color": "#FF2200", "shape": {"type": "box",
         "center": [0, 0, 0.1], "size": [0.25, 0.25, 0.15]}},
    ]}
    board = {"size": [480, 270], "fps": 6, "shots": [
        {"frames": 4, "from": [0, 0, 1], "to": [10, 0, 1]},
        {"frames": 2, "from": [180, 0, 1], "to": [180, 0, 1]},
    ]}
    (root / "model.json").write_text(json.dumps(scene))
    (root / "cuts.json").write_text(json.dumps(board))
    video(root, "--storyboard", "cuts.json", "--director", "director.html")


def exercise(root, page):
    errors = []
    page.on("pageerror", lambda error: errors.append(str(error)))
    page.on("request", lambda r: errors.append(r.url) if r.url.startswith("http") else None)
    page.set_content((root / "director.html").read_text(encoding="utf-8"))
    get = page.locator
    expect(get("#error")).to_be_hidden()
    get(".cut canvas").first.scroll_into_view_if_needed()
    expect(get(".cut canvas").first).to_have_attribute("data-ready", "true", timeout=30000)
    # Check that the GPU actually painted the red button on top of the panel.
    red, green, blue, alpha = get(".cut canvas").first.evaluate(
        "el => [...el.getContext('2d').getImageData(el.width/2,el.height/2,1,1).data]"
    )
    assert red > max(green, blue) and alpha == 255
    get("#image").click()
    expect(get("#focus")).to_have_value("Button")
    get("#to").click()
    expect(get("#scrub")).to_have_value("3")
    rect = get("#image").bounding_box()
    x, y = rect["x"]+rect["width"]/2, rect["y"]+rect["height"]/2

    def drag(dx, dy):
        page.mouse.move(x, y)
        page.mouse.down()
        page.mouse.move(x+dx, y+dy, steps=3)
        page.mouse.up()

    drag(64, 0)
    assert float(get("#yaw").input_value()) < 10
    get("#undo").click()
    expect(get("#yaw")).to_have_value("10")
    get("#redo").click()
    page.keyboard.down("Shift")
    drag(0, 20)
    page.keyboard.up("Shift")
    assert float(get("#ay").input_value()) > 50
    page.mouse.wheel(0, -80)
    expect(get("#zoom")).not_to_have_value("1")
    get("#duration").fill("8")
    get("#duration").press("Enter")
    expect(get("#scrub")).to_have_value("7")
    get("#copy").click()
    get("#later").click()
    expect(get("#shot")).to_have_text("Shot 03")
    get("#remove").click()
    get("#add").click()
    get("#back").select_option("solid")
    get("#grid").click()
    expect(get("#guides")).to_be_visible()
    with page.expect_download() as data:
        get("#save").click()
    data.value.save_as(root / "edited.json")
    plan = json.loads((root / "edited.json").read_text())
    assert len(plan["shots"]) == 3
    shot = plan["shots"][0]
    assert shot["focus"] == "Button" and shot["to"][2] > 1
    assert shot["from"] == [0, 0, 1] and shot["anchor"][1] > 0.5
    get("#file").set_input_files(root / "model.json")
    expect(get("#error")).to_be_visible()
    expect(get(".cut")).to_have_count(3)
    get("#file").set_input_files(root / "edited.json")
    expect(get("#error")).to_be_hidden()
    expect(get("#scrub")).to_have_value("0")
    get("#play").click()
    expect(get("#scrub")).not_to_have_value("0")
    get("#play").click()
    page.set_viewport_size({"width": 360, "height": 800})
    assert page.evaluate("document.documentElement.scrollWidth <= innerWidth")
    assert not errors, errors
    video(root, "--storyboard", "edited.json", "--frame", "7", "-o", "proof.png")
    assert (root / "proof.png").read_bytes().startswith(b"\x89PNG")


if __name__ == "__main__":
    with tempfile.TemporaryDirectory() as d, sync_playwright() as p:
        root = Path(d)
        fixture(root)
        browser = p.chromium.launch(
            executable_path=os.environ.get("CHROMIUM"),
            args=["--enable-unsafe-swiftshader", "--use-angle=swiftshader"],
        )
        exercise(root, browser.new_page(offline=True, accept_downloads=True, viewport={"width":1280,"height":924}))
        browser.close()
        print("Verified WebGL picking, shot edits, playback and native rendering.")
