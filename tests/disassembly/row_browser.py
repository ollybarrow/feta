"""Exercise picking, preview and guarded MCP replay. Pass a Feta binary as argv[1]."""

import json
import os
from pathlib import Path
import subprocess
import sys
import tempfile

from browser import download, open_view, sync_playwright, wait
from verification_browser import picked


EXAMPLE = Path("examples/disassembly/loft.json")
EXPECTED = json.loads(EXAMPLE.with_name("loft-row.json").read_text())


def check(page, viewer, touch):
    get = page.locator
    open_view(page, viewer)
    source = page.evaluate("JSON.stringify(source)")
    page.get_by_title("Front view", exact=True).click()
    wait(page, "!yaw && !pitch && !dirty")
    for selector in ("#measure", "#rowStart"):
        if touch:
            get(selector).tap()
        else:
            get(selector).press("Enter")
        wait(page, "!dirty")
    assert get("#rowSolve").is_disabled()

    def pick(name, y):
        hit, x, y = picked(page, [0, y/1000, .14])
        assert hit == name
        (page.touchscreen.tap if touch else page.mouse.click)(x, y)
        wait(page, "!dirty")

    pick("Upper shelf", 905)
    pick("Base", 30)
    assert get("#rowSolve").is_disabled()
    get("#rowAdd").press("End")
    wait(page, "rowEdit.members.size === 3")
    pick("Lower shelf", 330)
    assert page.evaluate("rowEdit.k === 1 && rowEdit.members.size === 4")
    assert get("#rowChips .fixed").count() == 2
    get("#rowAxes button").first.click()
    get("#rowSolve").click()
    wait(page, "$('rowStatus').classList.contains('error')")
    assert get("#rowScene").is_hidden() and page.evaluate("!rowEdit.moves")
    get("#rowAxes button").nth(1).press("Space")
    get("#rowSolve").press("Enter")
    wait(page, "rowEdit?.result && !dirty")
    gaps = page.evaluate("rowEdit.result.hits.map(h=>h.mm)")
    assert len(gaps) == 3 and all(abs(v-350.4) < .001 for v in gaps), gaps
    shifts = page.evaluate("rowEdit.order.map(p=>(p.moved[1]-p.center[1])*1000)")
    assert all(abs(a-b) < .001 for a, b in zip(shifts, [0, 101.4, -90.2, 0]))
    original = "parts.every(p=>p.center.every((v,i)=>p.moved[i]===v))"
    get("#rowBefore").click()
    wait(page, "!dirty")
    assert page.evaluate(original) and get("#rowRecipe").is_disabled()
    get("#rowBefore").click()
    wait(page, "!dirty")
    assert not page.evaluate(original)
    recipe = download(page, "#rowRecipe")
    assert recipe == EXPECTED
    scene = download(page, "#rowScene")
    heights = [p["shape"]["center"][1]*1000 for p in scene["parts"][-4:]]
    assert all(abs(a-b) < .001 for a, b in zip(heights, [30, 431.4, 814.8, 1198.2]))
    get("#rowClear").click()
    wait(page, "!dirty")
    assert page.evaluate(original) and get("#rowSolve").is_disabled()
    page.keyboard.press("Escape")
    wait(page, "!rowEdit && measuring")
    page.keyboard.press("Escape")
    wait(page, "!measuring && !dirty")
    assert page.evaluate("JSON.stringify(source)") == source
    return recipe


def replay(root, recipe):
    saved = root/"recipe.json"
    output = root/"verified"
    cmd = [sys.executable, "-B", "examples/agents/space_row.py", sys.argv[1],
           EXAMPLE, saved, "-o", output]
    saved.write_text(json.dumps(recipe))
    subprocess.run(cmd, check=True, capture_output=True)
    report = json.loads((output/"report.json").read_bytes())
    assert report["pass"] and report["totalToolCalls"] == 9 and report["lockedParts"] == 5
    assert report["changedParts"] == ["Lower shelf", "Upper shelf"]
    for key in ("nativeMm", "deliveredMm"):
        assert len(report[key]) == 3 and all(abs(v-350.4) < .001 for v in report[key])
    assert subprocess.run(cmd, capture_output=True).returncode != 0
    # A new stock thickness must recompute positions, then replay without drift.
    scene = json.loads(EXAMPLE.read_bytes())
    lower = next(part for part in scene["parts"] if part["name"] == "Lower shelf")
    lower["shape"]["size"][1] += 9
    variant = root/"thicker.json"
    variant.write_text(json.dumps(scene))
    for source, dest in [(variant, root/"thick"), (root/"thick/scene.json", root/"repeat")]:
        subprocess.run([*cmd[:4], source, saved, "-o", dest], check=True, capture_output=True)
        report = json.loads((dest/"report.json").read_bytes())
        assert report["pass"] and all(abs(v-347.4) < .001 for v in report["deliveredMm"])
    assert not report["changedParts"]
    recipe["lockParts"].remove("Back")
    saved.write_text(json.dumps(recipe))
    cmd[-1] = root/"invalid"
    assert subprocess.run(cmd, capture_output=True).returncode != 0 and not cmd[-1].exists()


def main(root):
    viewer = root/"build.html"
    subprocess.run([sys.argv[1], "visualize", EXAMPLE, "-o", viewer], check=True, capture_output=True)
    with sync_playwright() as pw:
        browser = pw.chromium.launch(executable_path=os.getenv("CHROMIUM"),
                                     args=["--enable-unsafe-swiftshader"])
        for w, h, touch in [(890, 720, False), (390, 780, True)]:
            page = browser.new_page(viewport={"width": w, "height": h}, has_touch=touch)
            errors = []
            page.on("pageerror", lambda e: errors.append(str(e)))
            page.on("request", lambda r: errors.append(r.url) if r.url.startswith("http") else None)
            recipe = check(page, viewer, touch)
            page.close()
            assert not errors, errors
            print(w, "three equal 350.4 mm openings, fixed ends and reversible preview")
        browser.close()
    replay(root, recipe)
    print("Verified both edited shelves and all three gaps on the reopened GLB")


if __name__ == "__main__":
    with tempfile.TemporaryDirectory() as tmp:
        main(Path(tmp))
