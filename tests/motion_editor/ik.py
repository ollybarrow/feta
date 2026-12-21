"""Optional offline IK comparison. Supply the built Feta binary as argv[1]."""

import json
import os
from pathlib import Path
import tempfile

from playwright.sync_api import expect, sync_playwright

from browser import run


def exercise(root, page):
    report = json.loads((root / "report.json").read_text(encoding="utf-8"))
    samples = report["samples"]
    errors = []
    page.on("pageerror", lambda error: errors.append(str(error)))
    page.on("request", lambda r: errors.append(r.url) if r.url.startswith("http") else None)
    page.set_default_timeout(120000)
    page.set_content((root / "review.html").read_text(encoding="utf-8"))
    get = page.locator
    expect(get("#error")).to_be_hidden()
    expect(get("#solved")).to_have_attribute("aria-pressed", "true")
    expect(get("#part")).to_have_text(report["part"])
    assert get("#values dt").all_text_contents() == report["controls"]
    assert get("#waypoints option").count() == len(report["targets"]) + 1

    # Compare the same sample in both rigs. The original Reach pose misses
    # at least one intermediate target, while the result tracks every point.
    get("#seed").click()
    get("#worst").click()
    i = int(get("#time").input_value())
    baseline = get("#distance").inner_text()
    pose = get("#model").evaluate("c => c.toDataURL()")
    get("#solved").click()
    assert int(get("#time").input_value()) == i
    assert get("#model").evaluate("c => c.toDataURL()") != pose
    assert get("#distance").inner_text() != baseline
    get("#worst").click()
    i = int(get("#time").input_value())
    assert samples[i]["error"] == max(s["error"] for s in samples)
    assert get("#trails").evaluate("""c => {
      const g=c.getContext('2d');
      return g.getImageData(0,0,c.width,c.height).data.some(n=>n>0);
    }""")
    get("#guides").click()
    expect(get("#trails")).to_be_hidden()
    get("#guides").click()
    get("#top").click()
    get("#waypoints").select_option(index=2)
    target = report["targets"][1]
    i = int(get("#time").input_value())
    assert abs(samples[i]["time"] - target[0]) < 1e-9
    get("#prev").click()
    expect(get("#time")).to_have_value("0")
    get("#next").click()
    expect(get("#time")).to_have_value(str(i))
    get("#graph").click(position={"x": 2, "y": 5})
    expect(get("#time")).to_have_value("0")
    get("#play").click()
    expect(get("#time")).not_to_have_value("0", timeout=120000)
    get("#time").press("Home")
    expect(get("#play")).to_have_attribute("aria-label", "Play")
    page.set_viewport_size({"width": 360, "height": 800})
    get("#fit").click()
    assert page.evaluate("document.documentElement.scrollWidth <= innerWidth")
    expect(get("#error")).to_be_hidden()
    assert not errors, errors


if __name__ == "__main__":
    source = Path(__file__).resolve().parents[2] / "examples/motion"
    with tempfile.TemporaryDirectory() as directory, sync_playwright() as p:
        root = Path(directory)
        run(root, "solve-motion", source / "reach.json", source / "reach-ik.json",
            "--review", "-o", "out")
        browser = p.chromium.launch(
            executable_path=os.environ.get("CHROMIUM"),
            args=["--enable-unsafe-swiftshader", "--use-angle=swiftshader"],
        )
        exercise(root / "out", browser.new_page(offline=True, viewport={"width": 1120, "height": 780}))
        browser.close()
        print("Verified offline IK playback, seed comparison, waypoints and path markers.")
