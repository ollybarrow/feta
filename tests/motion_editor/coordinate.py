"""Optional offline schedule review. Supply the built Feta CLI as argv[1]."""

import os
from pathlib import Path
import tempfile

from playwright.sync_api import expect, sync_playwright

from browser import run
from review import EXAMPLES, read


def exercise(root, page):
    run(root, "coordinate-motion", EXAMPLES / "junction.json",
        EXAMPLES / "junction-schedule.json", "--review", "-o", "out")
    out = root / "out"
    schedule = read(out / "schedule.json")
    waits = sorted(
        (wait for payload in schedule["payloads"] for wait in payload["waits"]),
        key=lambda wait: wait["startFrame"],
    )
    conflict = min(hit["frame"] for hit in schedule["baselineConflicts"])
    assert waits and not float(conflict).is_integer()

    errors = []
    page.set_default_timeout(60_000)
    page.on("pageerror", lambda error: errors.append(str(error)))
    page.on("request", lambda r: errors.append(r.url) if r.url.startswith("http") else None)
    page.set_content((out / "review.html").read_text(encoding="utf-8"))
    get = page.locator

    def scheduled():
        expect(get("#alternative")).to_have_attribute("aria-pressed", "true")
        expect(get("#original")).to_have_attribute("aria-pressed", "false")
        expect(get("#verdict")).to_contain_text("pass")
        expect(get("#schedule")).to_be_visible()
        expect(get("#scheduleRows > div")).to_have_count(2)
        expect(get("#firstConflict")).to_be_hidden()
        expect(get("#nextWait")).to_be_visible()
        expect(get("#releaseWait")).to_be_visible()

    def jump(button, frame):
        get(button).click()
        time = float(get("#scrub").input_value())
        assert abs(time - frame / schedule["fps"]) < 1e-6, (button, time, frame)

    expect(get("#error")).to_be_hidden()
    expect(get("#alternative")).to_contain_text("Scheduled")
    scheduled()
    rows = get("#scheduleRows > div")
    expect(rows.nth(1)).to_contain_text("Waiting")
    rows.nth(1).locator("button").first.click()
    assert get("#part").input_value() in schedule["payloads"][1]["parts"]
    for wait in waits:
        jump("#nextWait", wait["startFrame"])
        jump("#releaseWait", wait["endFrame"])
    jump("#nextWait", waits[0]["startFrame"])

    # Swept conflict times can lie between the measured clearance samples.
    get("#original").click()
    expect(get("#original")).to_have_attribute("aria-pressed", "true")
    expect(get("#alternative")).to_have_attribute("aria-pressed", "false")
    expect(get("#firstConflict")).to_be_visible()
    expect(get("#nextWait")).to_be_hidden()
    expect(get("#releaseWait")).to_be_hidden()
    get("#track").select_option(index=1)
    jump("#firstConflict", conflict)
    expect(get("#track option:checked")).to_contain_text("Amber ↔ Teal")
    expect(get("#gap")).to_have_text("Between samples")
    expect(get("#timingResult")).to_contain_text("Swept boxes conflict")
    expect(get("#witness")).to_be_hidden()

    get("#alternative").click()
    scheduled()
    get("#fps").fill("24" if schedule["fps"] != 24 else "12")
    get("#fps").press("Enter")
    expect(get("#stale")).to_be_visible()
    expect(get("#schedule")).to_be_hidden()
    get("#undo").click()
    expect(get("#stale")).to_be_hidden()
    scheduled()
    with page.expect_download() as data:
        get("#save").click()
    exported = root / "exported.json"
    data.value.save_as(exported)
    assert read(exported) == read(out / "motion.json")

    page.set_viewport_size({"width": 360, "height": 800})
    for button in ["#original", "#alternative"]:
        get(button).click()
        expect(get("#schedule")).to_be_visible()
        assert page.evaluate("document.documentElement.scrollWidth <= innerWidth")
    expect(get("#error")).to_be_hidden()
    assert not errors, errors


if __name__ == "__main__":
    with tempfile.TemporaryDirectory() as directory, sync_playwright() as p:
        browser = p.chromium.launch(
            executable_path=os.environ.get("CHROMIUM"),
            args=["--enable-unsafe-swiftshader", "--use-angle=swiftshader"],
        )
        exercise(Path(directory), browser.new_page(
            offline=True, accept_downloads=True, viewport={"width": 1160, "height": 940},
        ))
        browser.close()
        print("Verified scheduled waits, swept conflicts, undo and offline motion export.")
