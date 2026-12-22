"""Optional Playwright test. Run from the checkout with a Feta binary as argv[1]."""

import json
import os
from pathlib import Path
import subprocess
import sys
import tempfile
import time

from playwright.sync_api import sync_playwright


def wait(page, expression):
    # Keep the viewer's CSP intact. Chromium blocks the injected poller's eval.
    deadline = time.monotonic()+60
    while not page.evaluate(expression):
        if time.monotonic() >= deadline:
            raise AssertionError(expression)
        page.wait_for_timeout(40)


def download(page, button):
    with page.expect_download() as saved:
        page.locator(button).click()
    return json.loads(saved.value.path().read_bytes())


def open_view(page, path):
    page.set_content(path.read_text(encoding="utf-8"))
    wait(page, "!!renderer && canvas.width > 0 && !dirty")


def measure(page, selector, expected):
    bounds = page.locator(selector).bounding_box()
    found = [bounds[k] for k in ("x", "y", "width", "height")]
    assert all(abs(a-b) <= 2 for a, b in zip(found, expected)), (selector, found)
    print(selector, found)


def check_motion(page, path):
    open_view(page, path)
    get = page.locator
    assert get("#enter").is_visible() and not get("#dock").is_visible()
    assert get("#enter").evaluate("el=>getComputedStyle(el).color") == "rgb(255, 255, 255)"
    get("#enter").click()
    wait(page, "canvas.clientWidth === 890 && !dirty")
    measure(page, "#viewport", [0, 0, 890, 720])
    measure(page, "#orbit", [795, 7, 87, 36])
    measure(page, "#dock", [350, 655, 190, 40])
    page.mouse.move(290, 290)
    wait(page, "hoverPart?.name === 'board'")
    assert get("#action").inner_text() == "Fit board"
    page.mouse.click(290, 290)
    wait(page, "!editor.hidden && !dirty")
    get("#request").fill("make this black")
    get("#try").click()
    # Starting playback from an open preview must leave the play button
    # focused so a second Space pauses it, after the editor closes.
    get("#watch").focus()
    page.keyboard.press("Space")
    assert page.evaluate("!pending && editor.hidden && document.activeElement === watch")
    get("#restart").click()
    wait(page, "time === 1 && !playing && !dirty")
    get("#action").click()
    wait(page, "!playing && time === 0 && !dirty")
    assert page.evaluate("parts.every(p=>p.moved.every((v,k)=>v===p.center[k]))")
    assert get("#action").inner_text() == "Remove board"
    get("#action").click()
    wait(page, "!playing && time === 1 && !dirty")
    assert page.evaluate("Math.abs(selected.moved[1]-selected.center[1]-selected.move[1])<1e-8")
    get("#viewport").press("ArrowRight")
    wait(page, "document.getElementById('orbit').offsetWidth === 174")
    measure(page, "#orbit", [708, 7, 174, 36])
    get("#homeView").click()
    assert page.evaluate("selected.name === 'board' && zoom === 1")
    get("#spin").click()
    wait(page, "rotating && getComputedStyle(pin).opacity === '0'")
    page.wait_for_timeout(550)
    assert page.evaluate("getComputedStyle(pin).opacity === '0'")
    get("#spin").click()
    wait(page, "!rotating && getComputedStyle(pin).opacity === '1'")
    page.mouse.move(125, 440)
    page.mouse.down()
    page.mouse.move(180, 440)
    page.mouse.up()
    page.mouse.wheel(0, -90)
    wait(page, "zoom>1")
    assert page.evaluate("selected.name === 'board' && editor.hidden")
    page.keyboard.press("Escape")
    assert get("#enter").is_visible()
    assert page.evaluate("time === 1 && selected.name === 'board'")


def check_edit(page, path):
    open_view(page, path)
    get = page.locator
    assert get("#dock").is_visible() and not get("#watch").is_visible()
    page.touchscreen.tap(180, 365)
    wait(page, "!editor.hidden")
    assert get("#partName").input_value() == "board"
    get("#request").fill("Shorten the binding by 2 mm")
    get("#try").click()
    assert page.evaluate("pending === null")
    job = download(page, "#handoff")
    assert job["part"] == "board" and job["lockParts"] == ["wall brackets"]
    assert len(job["pointM"]) == 3 and job["instruction"].startswith("Shorten")
    assert job["pointSource"] == "pickedSurface"
    before = download(page, "#saveScene")
    get("#request").fill("Make this black")
    get("#request").press("Enter")
    assert get("#saveScene").is_disabled()
    get("#try").click()
    saved = download(page, "#saveScene")
    assert saved["parts"][1]["color"] == "#1B1B1B"
    saved["parts"][1]["color"] = before["parts"][1]["color"]
    assert saved == before
    get("#back").click()
    assert download(page, "#saveScene") == before
    rect = get("#editor").bounding_box()
    assert 0 <= rect["x"] and rect["x"] + rect["width"] <= 390
    page.keyboard.press("Escape")
    assert not get("#editor").is_visible()


def exercise(browser, root):
    errors = []
    for mobile, filename, check in [(False, "review/viewer.html", check_motion),
                                     (True, "static.html", check_edit)]:
        size = dict(width=390, height=780) if mobile else dict(width=890, height=720)
        page = browser.new_page(viewport=size, has_touch=mobile)
        page.set_default_timeout(90000)
        page.on("pageerror", lambda error: errors.append(str(error)))
        page.on("request", lambda r: errors.append(r.url) if r.url.startswith("http") else None)
        check(page, root / filename)
        page.close()
    assert not errors, errors


def main(root):
    binary = str(Path(sys.argv[1]).resolve())
    board = root / "ridge"
    subprocess.run([sys.executable, "-B", "examples/disassembly/board.py", board], check=True)
    scene = board / "scene.json"
    for args in [["disassemble", scene, "--plan", board / "rules.json", "-o", root / "review"],
                 ["visualize", scene, "-o", root / "static.html"]]:
        subprocess.run([binary, *args], capture_output=True, check=True)
    with sync_playwright() as pw:
        browser = pw.chromium.launch(executable_path=os.getenv("CHROMIUM"),
                                     args=["--enable-unsafe-swiftshader"])
        exercise(browser, root)
        browser.close()


if __name__ == "__main__":
    with tempfile.TemporaryDirectory() as temp:
        main(Path(temp))
