"""Run with python3 tests/mechanical_pippin.py /path/to/Pippin.html."""

import json
import os
from pathlib import Path
import sys

from playwright.sync_api import expect, sync_playwright


def picture(page):
    # Let dirty frames reach the compositor, then compare just the toy area.
    page.evaluate("() => new Promise(done => requestAnimationFrame(() => requestAnimationFrame(done)))")
    w, h = page.viewport_size.values()
    return page.screenshot(clip=dict(x=w // 4, y=h // 4, width=w // 2, height=h // 2))


def simulation(page):
    expect(page.locator("#hint")).to_be_visible()
    rotate = page.locator("#rotate").bounding_box()
    assert rotate == dict(x=795, y=7, width=87, height=36)
    page.mouse.move(445, 390)
    page.mouse.down()
    expect(page.locator("#hint")).to_be_hidden()
    rest = picture(page)
    page.mouse.move(630, 390)
    assert picture(page) != rest, "Dragging the chassis should roll the toy"
    page.mouse.move(445, 390)
    assert picture(page) == rest, "A reversed push should retrace the same pose"
    page.mouse.up()
    expect(page.locator("#reset")).to_be_hidden()
    page.keyboard.press("ArrowLeft")
    assert picture(page) != rest
    page.mouse.move(50, 220)
    page.mouse.down()
    page.mouse.move(170, 280)
    page.mouse.up()
    assert page.locator(".camera").bounding_box() == dict(x=708, y=7, width=174, height=36)
    assert page.locator("#rotate").bounding_box() == rotate
    page.locator("#reset").click()
    expect(page.locator("#reset")).to_be_hidden()
    page.locator("#restart").click()
    expect(page.locator("#play")).to_have_text("Pause")
    expect(page.locator("#hint")).to_be_visible(timeout=90000)
    expect(page.locator("#play")).to_have_text("Play")
    return rest


def drive(page, rest):
    page.evaluate("location.hash = 'drive'")
    inside = page.locator("#inside")
    expect(inside).to_have_attribute("aria-pressed", "true")
    cutaway = picture(page)
    assert cutaway != rest, "The gears should be exposed"
    inside.click()
    expect(inside).to_have_attribute("aria-pressed", "false")
    assert picture(page) == rest, "Closing the cutaway must restore the full model"
    inside.click()
    page.keyboard.press("ArrowRight")
    assert picture(page) != cutaway


def assembly(page):
    page.evaluate("location.hash = 'build'")
    expect(page.locator("#step")).to_be_visible()
    expect(page.locator("#inside")).to_be_hidden()
    steps = json.loads(page.locator("#steps").text_content())
    assert len(steps) > 1
    expect(page.locator("#previous")).to_be_disabled()
    first = picture(page)
    for i, step in enumerate(steps):
        if i:
            page.locator("#next").click()
        expect(page.locator("#count")).to_have_text(f"{i + 1} / {len(steps)}")
        expect(page.locator("#title")).to_have_text(step["title"])
        expect(page.locator("#instruction")).to_have_text(step["text"])
    expect(page.locator("#next")).to_be_disabled()
    assert picture(page) != first, "The complete build should differ from step one"
    page.keyboard.press("ArrowLeft")
    expect(page.locator("#title")).to_have_text(steps[-2]["title"])
    page.locator("#restart").click()
    expect(page.locator("#count")).to_have_text(f"1 / {len(steps)}")
    expect(page.locator("#count")).to_have_text(f"2 / {len(steps)}", timeout=90000)
    page.locator("#play").click()
    expect(page.locator("#play")).to_have_text("Play")


def phone(page):
    page.set_viewport_size(dict(width=390, height=844))
    step = page.locator("#step").bounding_box()
    dock = page.locator(".transport").bounding_box()
    for box in (step, dock):
        assert 0 <= box["x"] <= 390 - box["width"]
    assert step["y"] + step["height"] < dock["y"] == 779
    page.locator("#previous").tap()
    expect(page.locator("#previous")).to_be_disabled()
    page.locator("#simulate").tap()
    expect(page.locator("#hint")).to_be_visible()
    page.touchscreen.tap(195, 442)
    expect(page.locator("#hint")).to_be_hidden()
    expect(page.locator("#reset")).to_be_hidden()
    page.locator("#play").tap()
    expect(page.locator("#play")).to_have_text("Pause")
    page.locator("#play").tap()
    expect(page.locator("#play")).to_have_text("Play")
    page.locator("#assemble").tap()
    expect(page.locator("#step")).to_be_visible()


if __name__ == "__main__":
    with sync_playwright() as api:
        browser = api.chromium.launch(executable_path=os.environ.get("CHROMIUM"),
                                      args=["--enable-unsafe-swiftshader", "--use-angle=swiftshader"])
        page = browser.new_page(viewport=dict(width=890, height=720), has_touch=True,
                                offline=True, reduced_motion="reduce")
        page.set_default_timeout(120000)
        expect.set_options(timeout=30000)
        errors = []
        page.on("pageerror", lambda e: errors.append(str(e)))
        page.set_content(Path(sys.argv[1]).read_text(encoding="utf-8"))
        rest = simulation(page)
        drive(page, rest)
        assembly(page)
        phone(page)
        assert not errors, errors
        browser.close()
    print("Verified offline push, reverse, drive view, assembly playback and phone controls.")
