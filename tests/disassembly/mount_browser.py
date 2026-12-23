"""Optional end-to-end checks for both wall mounts. Run like browser.py."""

import os
from pathlib import Path
import subprocess
import sys
import tempfile

from browser import download, measure, open_view, sync_playwright, wait


def review(page, path):
    open_view(page, path)
    get = page.locator
    measure(page, "#viewport", [0, 0, 890, 720])
    measure(page, "#orbit", [795, 7, 87, 36])
    measure(page, "#dock", [350, 655, 190, 40])
    assert page.evaluate("mounting && document.activeElement===canvas && seconds===0")
    assert page.evaluate("Math.abs(payload.moved[1]-payload.half[1]-mount.room.floor)<1e-7")
    assert get("#action").inner_text() == "Hang the board"
    assert abs(page.evaluate("payload.lenses[0]*pixelsPerMetre") - 890*.42) < 1
    # Solve both arms against the same board-local grip from pickup through release.
    error = page.evaluate("""()=>{
      let error=0;
      const empty={tri(){},rod(){},ball(){},ellipsoid(){}};
      for(let i=135;i<=550;i++) {
        const board=mountOffset(i/100).map((v,k)=>payload.center[k]+v);
        const {grips}=drawHandler(empty,mount.room,board,i/100);
        for(const [index,grip] of grips.entries()) {
          const target=[index ? .18 : -.18,.12962,-.091];
          error=Math.max(error,Math.hypot(...sub(sub(grip,board),target)));
        }
      }
      return error;
    }""")
    assert error < 1e-6, error
    get("#action").hover()
    wait(page, "hoverPart===payload && !dirty")

    # Record the normal-speed clock without seeking or replacing animation frames.
    page.evaluate("""()=>{
      const advance=advanceMount;
      window.samples=[];
      advanceMount=now=>{
        if(!samples.length) window.start=last;
        advance(now);
        samples.push([seconds,(now-start)/1000,
          parts.every(p=>p===payload || p.moved.every((v,i)=>v===p.center[i]))]);
      };
    }""")
    get("#action").click()
    wait(page, "seconds===9.3 && !playing && !dirty")
    samples = page.evaluate("samples")
    print("normal playback", len(samples), "frames", samples[-1])
    assert samples[-2][1] < 9.3 <= samples[-1][1] + 1e-5
    assert all(locked and abs(t-min(max(elapsed, 0), 9.3)) < 1e-5 for t, elapsed, locked in samples)
    assert get("#action").inner_text() == "Tug the board"
    assert abs(page.evaluate("payload.lenses[1]*pixelsPerMetre") - 890*.71) < 1
    page.mouse.move(680, 280)
    wait(page, "hoverPart===payload && !dirty")
    page.mouse.down()
    page.mouse.move(680, 225)
    wait(page, "pull?.amount>0 && !dirty")
    assert page.evaluate("""Math.abs((payload.moved[1]-payload.center[1])*
                            pixelsPerMetre*Math.cos(pitch)-55)<.01 && Math.abs(yaw-.2)<1e-6""")
    page.mouse.up()
    wait(page, "!pull && !dirty")
    assert page.evaluate("parts.every(p=>p.moved.every((v,k)=>v===p.center[k]))")

    page.keyboard.down("Shift")
    page.mouse.move(680, 280)
    page.mouse.down()
    page.mouse.move(690, 266)
    page.mouse.up()
    page.keyboard.up("Shift")
    wait(page, "panX===10 && panY===-14 && !pull && $('orbit').offsetWidth===174")
    measure(page, "#orbit", [708, 7, 174, 36])
    get("#viewport").press("Home")
    wait(page, "panX===0 && !dirty")
    page.mouse.click(680, 280)
    wait(page, "!editor.hidden && selected===payload")
    get("#request").fill("make this black")
    get("#try").click()
    assert page.evaluate("pending!==null")
    get("#restart").click()
    wait(page, "!pending && !selected && seconds===0 && !dirty")
    get("#viewport").press("ArrowLeft")
    wait(page, "yaw<.6")
    page.keyboard.press("Escape")
    assert get("#mount").is_visible() and not get("#dock").is_visible()
    get("#mount").click()
    assert page.evaluate("mounting && document.activeElement===canvas")


def phone(page, path):
    open_view(page, path)
    get = page.locator
    measure(page, "#dock", [100, 711, 190, 44])
    assert get("#action").inner_text() == "Hang the cabinet"
    get("#action").tap()
    wait(page, "seconds===9.3 && !playing && !dirty")
    assert get("#action").inner_text() == "Lower the cabinet"
    page.touchscreen.tap(200, 320)
    wait(page, "!editor.hidden && selected===payload")
    get("#request").fill("Widen the shelf by 5 mm")
    job = download(page, "#handoff")
    assert job["pointSource"] == "pickedSurface" and job["part"] == "cabinet"
    assert set(job["lockParts"]) == {"left bracket", "right bracket"}
    assert len(download(page, "#saveScene")["parts"]) == 3
    get("#partAction").tap()
    wait(page, "seconds===0 && !playing && !dirty")
    assert page.evaluate("parts.every(p=>p===payload || p.center===p.moved)")


def main(root):
    binary = str(Path(sys.argv[1]).resolve())
    errors = []
    with sync_playwright() as pw:
        browser = pw.chromium.launch(executable_path=os.getenv("CHROMIUM"),
                                     args=["--enable-unsafe-swiftshader"])
        for name, check in [("board", review), ("shelf", phone)]:
            model, bundle = root/name, root/(name+"-review")
            subprocess.run([sys.executable, "-B", f"examples/disassembly/{name}.py", model],
                           check=True)
            subprocess.run([binary, "disassemble", model/"scene.json", "--plan",
                            model/"mount.json", "-o", bundle], check=True, capture_output=True)
            mobile = check is phone
            size = dict(width=390, height=780) if mobile else dict(width=890, height=720)
            page = browser.new_page(viewport=size, has_touch=mobile,
                                    reduced_motion="reduce" if mobile else "no-preference")
            page.set_default_timeout(90000)
            page.on("pageerror", lambda err: errors.append(str(err)))
            page.on("request", lambda r: errors.append(r.url) if r.url.startswith("http") else None)
            check(page, bundle/"viewer.html")
            assert page.evaluate("canvas.getContext('webgl').getError()===0")
            page.close()
        browser.close()
    assert not errors, errors


if __name__ == "__main__":
    with tempfile.TemporaryDirectory() as temp:
        main(Path(temp))
