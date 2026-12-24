"""Solve a surface gap from two off-axis picks in the offline Build station."""

import math
import os
from pathlib import Path
import subprocess
import sys
import tempfile

from browser import download, open_view, sync_playwright, wait
from placement_browser import RAIL
from verification_browser import picked


def gap(page, expected):
    # Verify both closest points against the known parallel faces of this
    # profile. The two clicked corners are 34 mm apart in Y.
    wait(page, "placement.gap.result && !dirty")
    result = page.evaluate("placement.gap.result")
    assert abs(result["mm"] - expected) < .001
    a, b = result["points"]
    assert abs(a[0]*1000 + 26) < .001
    assert abs(b[0]*1000 + 26 - expected) < .001
    assert abs(math.dist(a, b)*1000 - expected) < .001
    assert math.dist(a[1:], b[1:])*1000 < .001


def exercise(page, mobile):
    get = page.locator
    original = page.evaluate("source")

    def activate(selector):
        if mobile:
            get(selector).tap()
        else:
            get(selector).click()
        wait(page, "!dirty")

    def unchanged():
        assert page.evaluate("placement.shift.every(v=>v===0) && !placement.ready")
        assert get("#placeRequest").is_disabled() and get("#placeScene").is_disabled()

    activate("#compass button:nth-of-type(3)")
    wait(page, "!yaw && !pitch && !dirty")
    activate("#measure")
    click = page.touchscreen.tap if mobile else page.mouse.click
    for count, sign in enumerate((-1, 1), 1):
        _, x, y = picked(page, [.026*sign, -.017*sign, .016])
        click(x+2*sign, y-2*sign)
        wait(page, f"marks.length==={count} && !dirty")
    initial = page.evaluate("measurement()")
    assert math.dist(initial["deltaMm"], [52, -34, 0]) < .001
    assert initial["distanceMm"] > 62
    activate("#placeB")
    activate("#gapMode")
    gap(page, 52)
    assert get("#gapX").get_attribute("aria-pressed") == "true"
    assert get("#placement").evaluate("""el=>{
        const r=el.getBoundingClientRect();
        return r.left>=0 && r.right<=innerWidth && r.bottom<=innerHeight && el.scrollWidth<=el.clientWidth;
    }""")
    field = get("#gapTarget")
    for value in ("", "-1", "1000001"):
        field.fill(value)
        field.press("Enter")
        wait(page, "!dirty")
        unchanged()

    # The two profiles currently overlap in projection on Y and Z.
    assert get("#gapY").is_disabled() and get("#gapZ").is_disabled()
    field.fill("70")
    if mobile:
        activate("#gapApply")
    else:
        field.press("Enter")
    wait(page, "placement.ready && !dirty")
    gap(page, 70)
    assert picked(page, [.054, .011, .016])[0] == "Slider"
    activate("#placeBefore")
    unchanged()
    assert picked(page, [.054, .011, .016])[0] == "Rail"
    activate("#placeBefore")
    gap(page, 70)
    assert picked(page, [.054, .011, .016])[0] == "Slider"

    request = download(page, "#placeRequest")
    assert request["measurement"] == initial
    assert request["part"] == "Slider" and set(request["lockParts"]) == {"Rail", "Stop"}
    placement = request["placement"]
    assert placement["surfaceGapMm"] == 70
    target = placement["targetDeltaMm"]
    assert abs(target[0]-70) < .001 and target[1:] == initial["deltaMm"][1:]
    preview = download(page, "#placeScene")
    assert preview["parts"][:2] == original["parts"][:2]
    shape = preview["parts"][2]["shape"]
    assert shape["type"] == "profile_extrusion"
    assert math.dist(shape["origin"], [.018, 0, 0])*1000 < .001

    # A later XYZ edit must not send the agent a stale gap requirement.
    activate("#offsetMode")
    if mobile:
        activate("#placeReset")
        unchanged()
    get("#offsetX").fill("66")
    wait(page, "placement.ready && !dirty")
    revised = download(page, "#placeRequest")["placement"]
    assert "surfaceGapMm" not in revised and revised["targetDeltaMm"][0] == 66
    activate("#gapMode")
    gap(page, 66)

    if not mobile:
        # Separate the Y intervals. Y is now eligible, but no Y-only
        # translation could achieve less than the fixed 66 mm X gap.
        activate("#offsetMode")
        get("#offsetY").fill("60")
        activate("#gapMode")
        wait(page, "placement.gap.result && !dirty")
        assert page.evaluate("placement.gap.result.mm > 66")
        activate("#gapY")
        assert get("#gapY").get_attribute("aria-pressed") == "true"
        shift = page.evaluate("placement.shift")
        field.fill("20")
        assert get("#placeScene").is_disabled() and get("#placeRequest").is_disabled()
        activate("#gapApply")
        wait(page, "document.querySelector('#placeStatus').classList.contains('error')")
        assert page.evaluate("placement.shift") == shift
        assert get("#placeScene").is_disabled() and get("#placeRequest").is_disabled()
    if mobile:
        activate("#placeBack")
    else:
        page.keyboard.press("Escape")
    wait(page, "!placement && !caliper.hidden && !dirty")
    assert page.evaluate("measurement()") == initial and page.evaluate("source") == original
    assert page.evaluate("canvas.getContext('webgl').getError()===0")


def main(binary, root):
    path = root/"rail.html"
    subprocess.run([binary, "visualize", RAIL, "-o", path], capture_output=True, check=True)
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
            exercise(page, mobile)
            page.close()
        browser.close()
    assert not errors, errors


if __name__ == "__main__":
    with tempfile.TemporaryDirectory() as temp:
        main(sys.argv[1], Path(temp))
