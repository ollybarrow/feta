"""Offline workspace checks. Run with Playwright and a Feta binary as argv[1]."""

import os
from pathlib import Path
import subprocess
import sys
import tempfile

from browser import download, measure, open_view, sync_playwright, wait
from palette_browser import desktop_palette, mobile_palette


def guide_pose(page, index, seated=False):
    wait(page, f"!playing && !dirty && time===count-{index + int(seated)}")
    # Check the actual part positions, including the base and all future steps.
    assert page.evaluate("""index=>{
        if(station!=='guide' || selected!==lookup.get(steps[count-index-1].part)) return false;
        if(guideSteps.selectedIndex!==index) return false;
        if($('guideTile').tile!==selected.tile || $('guideTile').tint!==selected.rgb) return false;
        if(parts.filter(guideVisible).length!==parts.length-count+index+1) return false;
        return parts.every(p=>p.moved.every((v,k)=>{
          const offset=p.move && p.order<time ? p.move[k] : 0;
          return Math.abs(v-p.center[k]-offset)<1e-8;
        }));
    }""", index), index
    assert page.locator("#guideVerb").inner_text() == ("Replay" if seated else "Fit part")


def cove(page):
    get = page.locator
    get("#toBuild").click()
    wait(page, "station==='build' && time===0 && !dirty")
    desktop_palette(page)
    get("#benchExplode").click()
    wait(page, "time===count && !dirty")
    get("#viewport").press("ArrowLeft")
    get("#viewport").press("+")
    camera = page.evaluate("[yaw,pitch,zoom]")
    get("#change").click()
    get("#partName").select_option("lid")
    before = download(page, "#saveScene")
    lid = next(p for p in before["parts"] if p["name"] == "lid")
    lid["color"] = "#F06939"
    get("#request").fill("make this orange")
    get("#try").click()
    get("#try").click()
    get("#dismiss").click()

    get("#toGuide").click()
    guide_pose(page, 0)
    assert "−Y" in get("#guideHint").inner_text()
    order = page.evaluate("steps.map(step=>step.part).reverse()")
    assert len(order) == 8 and order[4] == "lid"
    assert set(order[-3:]) == {"screw-1", "screw-2", "screw-3"}
    get("#guideNext").click()
    guide_pose(page, 1)
    get("#guidePrev").click()
    guide_pose(page, 0)
    get("#guideSteps").select_option("4")
    guide_pose(page, 4)
    assert page.evaluate("selected.color==='#F06939'")
    get("#guideSteps").select_option("0")

    # Pause via the real control on the first intermediate pose, even on
    # software WebGL where a second round trip may miss the entire move.
    page.evaluate("""()=>{
      function pause() {
        if(time<count && playing) $('guidePlay').click();
        else if(time===count) requestAnimationFrame(pause);
      }
      requestAnimationFrame(pause);
    }""")
    get("#guidePlay").press("Space")
    wait(page, "!playing && !dirty && time<count")
    assert page.evaluate("time>count-1 && selected.moved[1]>selected.center[1]")
    assert get("#guideVerb").inner_text() == "Resume"
    paused = page.evaluate("[time,...selected.moved]")
    get("#toBuild").click()
    wait(page, "station==='build' && !dirty")
    get("#toGuide").click()
    wait(page, "station==='guide' && !playing && !dirty")
    assert page.evaluate("[time,...selected.moved]") == paused
    get("#guidePlay").click()
    guide_pose(page, 0, seated=True)

    page.emulate_media(reduced_motion="reduce")
    get("#guidePlay").click()  # Replay the seated part without advancing.
    guide_pose(page, 0, seated=True)
    for index in range(1, len(order)):
        get("#guideNext").click()
        guide_pose(page, index)
        get("#guidePlay").click()
        guide_pose(page, index, seated=True)
    assert "complete" in get("#guideProgress").inner_text().lower()
    get("#guideReset").click()
    guide_pose(page, 0)
    get("#toBuild").click()
    wait(page, "station==='build' && time===count && !dirty")
    assert camera[2] > 1 and page.evaluate("[yaw,pitch,zoom]") == camera
    get("#change").click()
    assert download(page, "#saveScene") == before
    print("Cove assembly", order)


def ridge(page):
    get = page.locator
    assert page.evaluate("mounting && seconds===0")
    get("#toBuild").tap()
    wait(page, "station==='build' && time===0 && !dirty")
    mobile_palette(page)
    for control in ("#toBuild", "#toSim", "#toGuide"):
        box = get(control).bounding_box()
        assert box and 0 <= box["x"] and box["x"]+box["width"] <= 321
    get("#toSim").tap()
    wait(page, "station==='sim' && inset && mounting && !dirty")
    box = get("#viewport").bounding_box()
    assert 0 < box["width"] <= 320 and 0 < box["height"] < 700
    get("#miniPlay").tap()
    wait(page, "seconds>0 && playing")
    get("#miniPlay").tap()
    wait(page, "!playing && !dirty")
    pose = page.evaluate("[seconds,...payload.moved]")
    assert 0 < pose[0] < 9.3
    get("#toGuide").tap()
    guide_pose(page, 0)
    get("#toSim").tap()
    wait(page, "inset && !playing && !dirty")
    assert page.evaluate("[seconds,...payload.moved]") == pose
    page.emulate_media(reduced_motion="reduce")
    get("#miniPlay").tap()
    wait(page, "seconds===mount.durationS && !playing && !dirty")
    page.emulate_media(reduced_motion="no-preference")
    get("#miniPlay").tap()
    wait(page, "fallen && !dirty")
    assert page.evaluate("Math.abs(payload.tilt)>1")
    get("#expandSim").tap()
    wait(page, "station==='sim' && !inset && fallen && !dirty")
    measure(page, "#viewport", [0, 0, 320, 700])
    assert page.evaluate("parts.every(p=>p===payload || p.moved.every((v,k)=>v===p.center[k]))")


def static(page):
    for control in ("#toSim", "#toGuide", "#benchExplode", "#miniPlay", "#guidePlay"):
        assert not page.locator(control).is_visible(), control
    assert page.locator("#change").is_visible()


def main(root):
    binary = str(Path(sys.argv[1]).resolve())
    board = root / "board"
    subprocess.run([sys.executable, "-B", "examples/disassembly/board.py", board], check=True)
    for name, model, plan in (("cove", Path("examples/disassembly"), "rules.json"),
                              ("ridge", board, "mount.json")):
        subprocess.run([binary, "disassemble", model/"scene.json", "--plan", model/plan,
                        "-o", root/name], check=True, capture_output=True)
    subprocess.run([binary, "visualize", board/"scene.json", "-o", root/"static.html"],
                   check=True, capture_output=True)
    errors = []
    with sync_playwright() as pw:
        browser = pw.chromium.launch(executable_path=os.getenv("CHROMIUM"),
                                     args=["--enable-unsafe-swiftshader"])
        for check, file in [(cove, "cove/viewer.html"), (ridge, "ridge/viewer.html"),
                            (static, "static.html")]:
            touch = check is ridge
            size = dict(width=320, height=700) if touch else dict(width=890, height=720)
            page = browser.new_page(viewport=size, has_touch=touch, reduced_motion="no-preference")
            page.set_default_timeout(90000)
            page.on("pageerror", lambda error: errors.append(str(error)))
            page.on("request", lambda r: errors.append(r.url) if r.url.startswith("http") else None)
            open_view(page, root / file)
            check(page)
            assert page.evaluate("canvas.getContext('webgl').getError()===0")
            page.close()
        browser.close()
    assert not errors, errors


if __name__ == "__main__":
    with tempfile.TemporaryDirectory() as temp:
        main(Path(temp))
