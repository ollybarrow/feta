"""Optional smoke test. Run with Python Playwright, Chromium and a built Feta CLI."""

import json
import os
from pathlib import Path
import subprocess
import sys
import tempfile

from playwright.sync_api import expect, sync_playwright


def render(root, *args):
    result = subprocess.run(
        [str(Path(sys.argv[1]).resolve()), "video", "button.json",
         "--storyboard", "cuts.json", *args],
        cwd=root, check=True, capture_output=True, text=True,
        env={**os.environ, "FETA_UPDATE_CHECK": "0"},
    )
    return json.loads(result.stdout)


def fixture(root):
    scene = {
        "version": 1,
        "name": "Controls",
        "parts": [
            {"name": "Panel", "shape": {"type": "box", "size": [1, 0.5, 0.1]}},
            {"name": "Button", "shape": {"type": "box",
             "center": [0, 0, 0.1], "size": [0.25, 0.25, 0.15]}},
        ],
    }
    board = {"size": [480, 270], "fps": 6, "shots": [
        {"frames": 4, "from": [0, 0, 1], "to": [10, 0, 1]},
        {"frames": 2, "from": [180, 0, 1], "to": [180, 0, 1]},
    ]}
    (root / "button.json").write_text(json.dumps(scene))
    (root / "cuts.json").write_text(json.dumps(board))
    render(root, "--editor", "preview.html")


def exercise(root, page):
    errors = []
    page.on("pageerror", lambda error: errors.append(str(error)))
    page.on("request", lambda r: errors.append(r.url) if r.url.startswith("http") else None)
    page.set_content((root / "preview.html").read_text(encoding="utf-8"))
    page.evaluate("""() => new Promise(resolve => {
      function ready() {
        if (displayed === index) resolve(true)
        else requestAnimationFrame(ready)
      }
      ready()
    })""")
    get = page.locator
    expect(get("#save")).to_be_disabled()
    # Hover and click at CSS coordinates, which differ from the native ID pixels.
    get("#image").hover()
    expect(get("#hover")).to_have_text("Button")
    get("#image").click()
    expect(get("#part")).to_have_value("Button")
    expect(get("#status")).to_have_text("Visible")
    expect(get("#end")).to_have_value("4")
    get("#title").fill("Push")
    get("#detail").fill("To start")
    get("#start").fill("1.5")
    expect(get("#save")).to_be_disabled()
    get(".cue").click()
    get("#next").click()
    expect(get("#frame")).to_have_text("Frame 1")
    get("#undo").click()
    expect(get("#start")).to_have_value("0")
    get("#end").fill("6")
    get("#prev").click()
    expect(get("#frame")).to_have_text("Frame 5")
    expect(get("#status")).to_have_text("Out of view")
    get("#next").click()
    expect(get("#status")).to_have_text("Visible")
    get('[value="topRight"]').click()
    get("#image").drag_to(get("#image"), source_position={
        "x": get("#image").bounding_box()["width"] * 0.90,
        "y": get("#image").bounding_box()["height"] * 0.12,
    }, target_position={"x": 30, "y": 30})
    expect(get('[value="topLeft"]')).to_have_attribute("aria-pressed", "true")
    with page.expect_download() as download:
        get("#save").click()
    download.value.save_as(root / "labels.json")
    get("#remove").click()
    expect(get("#save")).to_be_disabled()
    get("#file").set_input_files(root / "labels.json")
    expect(get("#title")).to_have_value("Push")
    expect(get("#detail")).to_have_value("To start")
    for w in [320, 768, 1024, 1360]:
        page.set_viewport_size({"width": w, "height": 840})
        assert page.evaluate("document.documentElement.scrollWidth <= innerWidth")
    assert not errors, errors
    for i, status in [(0, "visible"), (5, "hidden")]:
        result = render(root, "--callouts", "labels.json", "--frame", str(i), "-o", f"{i}.png")
        cue, = result["callouts"]
        assert cue["status"] == status and cue["part"] == "Button"
        assert cue["slot"] == "topLeft" and cue["text"] == "Push"


if __name__ == "__main__":
    with tempfile.TemporaryDirectory() as tmp, sync_playwright() as playwright:
        root = Path(tmp)
        fixture(root)
        browser = playwright.chromium.launch(executable_path=os.getenv("CHROMIUM"))
        try:
            exercise(root, browser.new_page(offline=True))
        finally:
            browser.close()
        print("Offline editor to Feta render passed.")
