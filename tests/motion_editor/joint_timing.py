"""Offline joint timing review. Supply the built Feta CLI as argv[1]."""
import json
import math
import os
from pathlib import Path
import tempfile

from playwright.sync_api import expect, sync_playwright

from browser import run


EXAMPLES = Path(__file__).resolve().parents[2] / "examples/motion"


def fixture(root):
    spec = json.loads((EXAMPLES / "stop-goals.json").read_text(encoding="utf-8"))
    spec["timing"] = {
        "mode": "stretch",
        "limits": {axis: {"speed": .5, "acceleration": 2} for axis in spec["controls"]},
    }
    (root / "request.json").write_text(json.dumps(spec), encoding="utf-8")
    run(root, "route-joints", EXAMPLES / "scene.json", "request.json", "--review", "-o", "out")


def exercise(root, page):
    report = json.loads((root / "out/report.json").read_text(encoding="utf-8"))
    timing = report["timing"]
    goal = report["goals"]["samples"][1]
    assert goal["scheduledTime"] > goal["time"]
    errors = []
    page.on("pageerror", lambda e: errors.append(str(e)))
    page.on("request", lambda r: errors.append(r.url) if r.url.startswith("http") else None)
    page.set_content((root / "out/review.html").read_text(encoding="utf-8"))
    get = page.locator

    def stop(index, time):
        expect(get("#goal")).to_have_value(str(index))
        assert abs(float(get("#scrub").input_value()) - time) < 1e-6
        expect(get("#goalError")).to_contain_text("mm")
        expect(get("#goalMarker")).to_be_visible()

    expect(get("#jointTiming")).to_be_visible()
    expect(get("#alternative")).to_have_attribute("aria-pressed", "true")
    expect(get("#jointDuration")).to_contain_text("→")
    expect(get(".jointRate svg path")).to_have_count(2)
    get("#goal").select_option("1")
    stop(1, goal["scheduledTime"])
    expect(get("#goal option:checked")).to_contain_text("→")
    get("#original").click()
    expect(get("#jointTiming")).to_be_hidden()
    stop(1, goal["time"])
    expect(get("#goal option:checked")).not_to_contain_text("→")
    get("#alternative").click()
    stop(1, goal["scheduledTime"])

    get("#rateJoint").select_option("lift")
    expect(get("#joint")).to_have_value("lift")
    lift = next(j for j in timing["joints"] if j["id"] == "lift")
    for i, field in enumerate(["peakSpeed", "peakAcceleration"]):
        row = get(".jointRate").nth(i)
        row.locator("button").click()
        live = row.locator("strong").text_content()
        assert math.isclose(float(live.split()[0]), lift[field], rel_tol=.001)
        assert live.endswith("m/s" if i == 0 else "m/s²")

    get(".jointRate input").first.press("End")
    stop(2, timing["duration"])
    get("#arrival").select_option("0")
    stop(1, goal["scheduledTime"])
    get("#nextGoal").click()
    stop(2, timing["duration"])
    get("#previousGoal").click()
    stop(1, goal["scheduledTime"])
    get("#fps").fill("12")
    get("#fps").press("Enter")
    expect(get("#jointTiming")).to_be_hidden()
    get("#undo").click()
    expect(get("#jointTiming")).to_be_visible()
    stop(1, goal["scheduledTime"])
    page.set_viewport_size({"width": 360, "height": 800})
    for selector in ["#jointTiming", "#goalBar"]:
        assert get(selector).evaluate("bar => bar.scrollWidth <= bar.clientWidth")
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
        print("Verified timed arrivals, joint peaks, chart seeking and edit invalidation.")
