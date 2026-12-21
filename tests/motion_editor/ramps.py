"""Compare planned speed and braking with and without a scheduled hold."""

import json
import os
from pathlib import Path
import tempfile

from playwright.sync_api import expect, sync_playwright

from browser import run
from review import read


def fixture(root):
    request = {"fps": 12, "clearance": .008, "payloads": []}
    parts = []
    for name, start in [("Red", [-.3, 0, 0]), ("Blue", [0, 0, -.3])]:
        parts.append({
            "name": name,
            "shape": {"type": "box", "center": start, "size": [.06] * 3},
        })
        waypoint = {"offset": [-2 * x for x in start], "frames": 24}
        payload = {"id": name, "parts": [name], "waypoints": [waypoint],
                   "limits": {"speed": .6, "acceleration": 1}}
        if name == "Red":
            payload["turn"] = {"pivot": start, "axis": [0, 1, 0]}
            waypoint["angle"] = -180
            payload["limits"].update(angularSpeed=180, angularAcceleration=300)
        request["payloads"].append(payload)
    scene = {"version": 1, "name": "Braking", "parts": parts}
    (root / "scene.json").write_text(json.dumps(scene))
    (root / "paths.json").write_text(json.dumps(request))
    run(root, "coordinate-motion", "scene.json", "paths.json", "--review", "-o", "out")


def exercise(root, page):
    schedule = read(root / "out/schedule.json")
    delayed, = [p for p in schedule["payloads"] if p["waitFrames"]]
    errors = []
    page.on("pageerror", lambda error: errors.append(str(error)))
    page.on("request", lambda r: errors.append(r.url) if r.url.startswith("http") else None)
    page.set_content((root / "out/review.html").read_text(encoding="utf-8"))
    get = page.locator
    menu = get("#rampPayload")
    phase = get("#rampPhase")
    values = get("#rampRows strong")
    get("#nextWait").click()
    expect(menu).to_have_value(delayed["id"])
    expect(phase).to_have_text("Waiting")
    expect(values.first).to_have_text("0 m/s")
    get("#releaseWait").click()
    expect(phase).to_have_text("Accelerating")
    get("#next").click()
    scheduled_speed = values.first.text_content()
    get("#original").click()
    expect(menu).to_have_value(delayed["id"])
    assert values.first.text_content() != scheduled_speed
    get("#alternative").click()
    expect(values.first).to_have_text(scheduled_speed)

    get("#original").click()
    menu.select_option("Red")
    expect(get("#rampRows svg")).to_have_count(2)
    expect(get("#rampRows")).to_contain_text("Limit 180°/s")
    get("#rampRows input").first.press("Home")
    expect(values).to_have_text(["0 m/s", "0 m/s²", "0°/s", "0°/s²"])

    def seek(frame):
        get("#rampRows input").first.evaluate(
            "(el,i) => {el.value=i;el.dispatchEvent(new Event('input'))}", frame)

    seek(6)
    expect(phase).to_have_text("Accelerating")
    expect(values.nth(1)).to_have_text("0.8438 m/s²")
    seek(12)
    expect(phase).to_have_text("Peak speed")
    expect(values).to_have_text(["0.5625 m/s", "0 m/s²", "168.8°/s", "0°/s²"])
    seek(18)
    expect(phase).to_have_text("Braking")
    expect(values.nth(1)).to_have_text("-0.8438 m/s²")
    page.set_viewport_size({"width": 360, "height": 800})
    assert page.evaluate("document.documentElement.scrollWidth <= innerWidth")
    assert get("#schedule").evaluate("s => s.scrollWidth <= s.clientWidth")
    menu.select_option("Blue")
    expect(get("#rampRows svg")).to_have_count(1)
    get("#rampRows input").press("End")
    expect(phase).to_have_text("Arrived")

    get("#fps").fill("24")
    get("#fps").press("Enter")
    expect(get("#ramp")).to_be_hidden()
    get("#undo").click()
    expect(get("#ramp")).to_be_visible()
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
        print("Verified planned speed, acceleration, braking, waits and edit invalidation.")
