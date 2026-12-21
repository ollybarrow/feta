"""Check live angles and mixed turn/slide waypoint times in the offline review."""

import json
import os
from pathlib import Path
import tempfile

from playwright.sync_api import expect, sync_playwright

from browser import run
from review import read


def fixture(root):
    # Two rising half-turns per carrier. Both reach the origin at the same
    # height at frame six if neither waits. Their arrival times then diverge.
    scene = {"version": 1, "name": "Towers", "parts": []}
    request = {"fps": 12, "clearance": .008, "payloads": []}
    for name, start, sign in [("Red", [-.3, 0, 0], -1), ("Blue", [0, 0, -.3], 1)]:
        scene["parts"].append({
            "name": name,
            "shape": {"type": "box", "center": start, "size": [.04] * 3},
        })
        request["payloads"].append({
            "id": name, "parts": [name],
            "turn": {"axis": [0, 1, 0], "pivot": [x / 2 for x in start]},
            "waypoints": [
                {"offset": [0, .015 * n, 0], "angle": sign * 180 * n, "frames": 6}
                for n in (1, 2)
            ],
        })
    (root / "scene.json").write_text(json.dumps(scene))
    (root / "paths.json").write_text(json.dumps(request))
    run(root, "coordinate-motion", "scene.json", "paths.json", "--review", "-o", "out")


def exercise(root, page):
    schedule = read(root / "out/schedule.json")
    assert schedule["delayFrames"] > 0
    errors = []
    page.on("pageerror", lambda error: errors.append(str(error)))
    page.on("request", lambda r: errors.append(r.url) if r.url.startswith("http") else None)
    page.set_content((root / "out/review.html").read_text(encoding="utf-8"))
    get = page.locator
    menu = get("#waypoint")
    expect(menu).to_be_visible()
    expect(get("#scheduleRows .waypointMark")).to_have_count(2)
    rows = get("#scheduleRows > div")
    angles = get(".turnAngle")
    assert get("#alternative").get_attribute("aria-pressed") == "true"
    get("#nextWait").click()
    frame = round(float(get("#scrub").input_value()) * schedule["fps"])
    for i, payload in enumerate(schedule["payloads"]):
        for wait in payload["waits"]:
            if wait["startFrame"] == frame:
                expect(rows.nth(i)).to_contain_text("Waiting")
                angle = wait["angle"]
                expect(angles.nth(i)).to_have_text(f"{angle:+g}°" if angle else "0°")

    for together in (False, True):
        if together:
            page.set_viewport_size({"width": 360, "height": 800})
            get("#original").click()
            assert page.evaluate("document.documentElement.scrollWidth <= innerWidth")
            assert get("#schedule").evaluate("s => s.scrollWidth <= s.clientWidth")
        options = get("#waypoint option").all_text_contents()
        assert len(options) == 5
        for i, payload in enumerate(schedule["payloads"]):
            for k, stop in enumerate(payload["arrivals"]):
                angle = (-1 if i == 0 else 1) * (k + 1) * 180
                frame = (k + 1) * 6 if together else stop
                label = f"{payload['id']} · {k+1} · {angle:+d}°"
                option, = [text for text in options if text.startswith(label)]
                menu.select_option(label=option)
                expect(get("#part")).to_have_value(payload["id"])
                expect(angles.nth(i)).to_have_text(f"{angle:+d}°")
                assert abs(float(get("#scrub").input_value()) - frame / schedule["fps"]) < 1e-6
    # One step back from a full turn verifies an interpolated signed angle.
    get("#prev").click()
    expect(angles.nth(0)).to_have_text("-330°")
    expect(angles.nth(1)).to_have_text("+330°")
    get("#alternative").click()
    assert get("#schedule").evaluate("s => s.scrollWidth <= s.clientWidth")
    expect(get("#error")).to_be_hidden()
    assert not errors, errors


if __name__ == "__main__":
    with tempfile.TemporaryDirectory() as directory, sync_playwright() as p:
        root = Path(directory)
        fixture(root)
        browser = p.chromium.launch(
            executable_path=os.environ.get("CHROMIUM"),
            args=["--enable-unsafe-swiftshader", "--use-angle=swiftshader"],
        )
        exercise(root, browser.new_page(offline=True, viewport={"width": 1160, "height": 940}))
        browser.close()
        print("Verified signed hinge angles, waypoint selection and simultaneous arrival times.")
