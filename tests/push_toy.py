"""Offline playback check. Supply the generated Pippin.html as argv[1]."""

import os
from pathlib import Path
import sys

from playwright.sync_api import sync_playwright


def check(page, html):
    errors = []
    page.on("pageerror", lambda e: errors.append(str(e)))
    page.set_default_timeout(120000)
    page.set_content(html)
    page.wait_for_selector("#hint", state="visible")
    rotate = page.locator("#rotate").bounding_box()
    assert rotate == dict(x=795, y=7, width=87, height=36)
    assert page.locator(".transport").bounding_box() == dict(x=350, y=655, width=190, height=40)

    def picture():
        page.evaluate("() => new Promise(done => requestAnimationFrame(() => requestAnimationFrame(done)))")
        return page.screenshot()

    page.mouse.move(430, 380)
    page.mouse.down()
    page.wait_for_selector("#hint", state="hidden")
    original = picture()
    page.mouse.move(680, 380)
    assert picture() != original, "A push should advance the toy"
    page.mouse.move(430, 380)
    assert picture() == original, "Reversing a held push must retrace the pose and camera"
    page.mouse.up()
    assert page.locator("#reset").is_hidden()

    page.mouse.move(40, 280)
    page.mouse.down()
    page.mouse.move(130, 300)
    page.mouse.up()
    assert page.locator(".camera").bounding_box() == dict(x=708, y=7, width=174, height=36)
    assert page.locator("#rotate").bounding_box() == rotate
    page.locator("#reset").click()
    page.keyboard.press("ArrowLeft")
    assert picture() != original
    page.set_viewport_size(dict(width=390, height=844))
    assert page.locator(".transport").bounding_box() == dict(x=100, y=779, width=190, height=40)
    page.touchscreen.tap(190, 420)
    assert page.locator("#reset").is_hidden()
    page.locator("#play").click()
    assert page.locator("#play").inner_text() == "Pause"
    page.locator("#play").click()
    assert page.locator("#play").inner_text() == "Play"
    assert not errors, errors


if __name__ == "__main__":
    with sync_playwright() as api:
        browser = api.chromium.launch(executable_path=os.environ.get("CHROMIUM"),
                                      args=["--enable-unsafe-swiftshader", "--use-angle=swiftshader"])
        check(browser.new_page(viewport=dict(width=890, height=720), has_touch=True,
                               offline=True, reduced_motion="reduce"), Path(sys.argv[1]).read_text())
        browser.close()
    print("Verified reversible push, orbit, controls, keyboard and touch playback.")
