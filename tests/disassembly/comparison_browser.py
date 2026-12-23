"""Review a revision offline. Run with Playwright and a Feta binary as argv[1]."""

import json
import os
from pathlib import Path
import subprocess
import sys
import tempfile

from browser import download, open_view, sync_playwright, wait
from verification_browser import picked


def generate(root):
    def key(name, x, height=20):
        return {"name": name, "shape": {"type": "box", "center": [x, height/2-10, 0],
                                        "size": [20, height, 20]}}

    # Different order, replaced centre key, raised right key and fixed left key.
    before, current = root/"before.json", root/"after.json"
    for file, parts in [
        (before, [key("Retired", 0), key("Left", -40), key("Right", 40)]),
        (current, [key("Right", 40, 30), key("Left", -40), key("New", 0)]),
    ]:
        file.write_text(json.dumps({"version": 1, "name": file.stem, "unit": "mm", "parts": parts}))
    checks = root/"checks.json"
    checks.write_text(json.dumps({"checks": [
        {"name": "Right", "unit": "mm", "points": [[40, 20, 0]], "tolerance": 0.1}
    ]}))
    output = root/"comparison.html"
    subprocess.run([sys.argv[1], "visualize", current, "--compare", before,
                    "--checks", checks, "-o", output], capture_output=True, check=True)
    return output


def drag(page, mobile):
    handle = page.locator("#wipeHandle")
    box = handle.bounding_box()
    x, y = box["x"] + box["width"]/2, box["y"] + box["height"]/2
    canvas = page.locator("#viewport").bounding_box()
    end = canvas["x"] + canvas["width"] * 0.24
    if mobile:
        session = page.context.new_cdp_session(page)
        for event, pos in [("touchStart", x), ("touchMove", end), ("touchEnd", None)]:
            points = [] if pos is None else [{"x": pos, "y": y}]
            session.send("Input.dispatchTouchEvent", {"type": event, "touchPoints": points})
        session.detach()
    else:
        page.mouse.move(x, y)
        page.mouse.down()
        page.mouse.move(end, y, steps=4)
        page.mouse.up()
    wait(page, "!dirty")
    assert 20 <= float(handle.get_attribute("aria-valuenow")) <= 28


def review(page, mobile):
    get = page.locator

    def activate(selector):
        button = get(selector)
        if mobile:
            button.tap()
        else:
            button.press("Enter")
        wait(page, "!dirty")

    def endpoint(key):
        get("#wipeHandle").press(key)
        wait(page, "!dirty")

    assert get("#toCompare").get_attribute("aria-pressed") == "true"
    assert get("#wipeHandle").get_attribute("role") == "slider"
    assert float(get("#wipeHandle").get_attribute("aria-valuenow")) == 50
    assert get("#showBefore b").inner_text() == "0 of 1 passed"
    assert get("#showAfter b").inner_text() == "1 of 1 passed"
    centre = [0, 0, 0]
    # The picking mask follows the divider even when neither camera nor
    # selection has changed. Both halves must use the same camera.
    assert picked(page, [-0.009, 0, 0])[0] == "Retired"
    assert picked(page, [0.009, 0, 0])[0] == "New"
    fixed = picked(page, [-0.04, 0, 0])
    assert fixed[0] == "Left"
    drag(page, mobile)
    assert picked(page, [-0.04, 0, 0]) == fixed
    assert picked(page, centre)[0] == "New"
    endpoint("End")
    name, x, y = picked(page, centre)
    assert name == "Retired"
    if mobile:
        page.touchscreen.tap(x, y)
    else:
        page.mouse.click(x, y)
    wait(page, "!dirty")
    assert page.evaluate("compared?.name === 'Retired' && editor.hidden")
    assert "Retired" in get("#compareName").inner_text()

    if mobile:
        index = get("#compareMenu").evaluate(
            "el=>Array.from(el.options).findIndex(o=>o.text.includes('Right'))")
        assert index >= 0
        get("#compareMenu").select_option(index=index)
    else:
        get("#compareList button").filter(has_text="Right").press("Enter")
    wait(page, "compared?.name === 'Right' && !dirty")
    assert get("#showBefore b").inner_text() == "10 mm"
    # The 20 mm reference lies 4.47e-7 mm above the float32 top face.
    assert get("#showAfter b").inner_text() == "4.47e-7 mm"
    activate("#soloPart")
    assert page.evaluate("""[...parts,...comparison.parts].every(
        p=>guideVisible(p)===(p.name==='Right'))""")
    get("#viewport").press("ArrowRight")
    wait(page, "!dirty")
    endpoint("End")
    # A point near the new top back corner projects outside the old key.
    tip = [0.034, 0.019, -0.006]
    assert picked(page, tip)[0] is None
    before = picked(page, [0.04, 0, 0])
    endpoint("Home")
    assert before[0] == "Right" and picked(page, [0.04, 0, 0]) == before
    assert picked(page, tip)[0] == "Right"
    activate("#showSplit")
    assert float(get("#wipeHandle").get_attribute("aria-valuenow")) == 50
    activate("#toBuild")
    assert not get("#wipeHandle").is_visible()
    assert page.evaluate("selected?.name === 'Right' && parts.every(guideVisible)")
    activate("#change")
    get("#request").fill("make this orange")
    activate("#try")
    activate("#try")
    saved = download(page, "#saveScene")
    assert saved["parts"][0]["color"] == "#F06939"
    assert [p["name"] for p in saved["parts"]] == ["Right", "Left", "New"]
    assert "comparison" not in saved
    activate("#dismiss")
    activate("#toCompare")
    assert page.evaluate("compared?.name === 'Right' && comparing")
    assert page.evaluate("compared.rgb !== compared.savedRGB && compared.savedRGB[0] < .8")
    activate("#toChecks")
    assert get("#checkName").inner_text() == "Right"
    assert page.evaluate("checking && !comparing && canvas.getContext('webgl').getError()===0")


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
        # With no plan and no changes, all parts remain available for
        # inspection. The menu also exposes unchanged names on a phone.
        same = root/"same.html"
        source = root/"after.json"
        subprocess.run([sys.argv[1], "visualize", source, "--compare", source, "-o", same],
                       check=True, capture_output=True)
        page = browser.new_page(viewport=dict(width=320, height=650))
        page.on("pageerror", lambda error: errors.append(str(error)))
        open_view(page, same)
        assert page.locator("#toChecks").is_hidden()
        assert page.locator("#prevRevision").is_hidden()
        assert page.locator("#nextRevision").is_hidden()
        assert page.locator("#compareCount").inner_text() == "0"
        page.locator("#compareMenu").select_option(index=1)
        wait(page, "!dirty")
        assert page.locator("#showBefore b").inner_text() == "20 × 30 × 20"
        assert page.locator("#showAfter b").inner_text() == "20 × 30 × 20"
        assert page.evaluate("document.body.scrollWidth <= innerWidth")
        browser.close()
    assert not errors, errors


if __name__ == "__main__":
    with tempfile.TemporaryDirectory() as temp:
        main(Path(temp))
