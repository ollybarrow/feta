"""Optional Playwright checks for releasing and editing a wall-mounted part."""

import json
import math
import os
from pathlib import Path
import subprocess
import sys
import tempfile

from browser import download, open_view, sync_playwright, wait
from playback_browser import check_framing


def on_surface(point, mesh, tolerance=0.0006):
    """Check the recovered rest point against the actual source triangles."""
    def sub(a, b):
        return [x-y for x, y in zip(a, b)]

    def dot(a, b):
        return sum(x*y for x, y in zip(a, b))

    indices = mesh["indices"]
    for i in range(0, len(indices), 3):
        a, b, c = [mesh["positions"][j] for j in indices[i:i+3]]
        if any(p < min(v)-tolerance or p > max(v)+tolerance
               for p, v in zip(point, zip(a, b, c))):
            continue
        u, v, w = sub(b, a), sub(c, a), sub(point, a)
        uu, uv, vv = dot(u, u), dot(u, v), dot(v, v)
        det = uu*vv-uv*uv
        if det <= 0:
            continue
        s = (vv*dot(w, u)-uv*dot(w, v))/det
        t = (uu*dot(w, v)-uv*dot(w, u))/det
        if min(s, t, 1-s-t) >= 0 and math.dist(w, [s*x+t*y for x, y in zip(u, v)]) < tolerance:
            return True
    return False


def edit_fallen(page, scene):
    # Find a real, unobstructed pixel near the callout without setting a pin.
    point = page.evaluate("""()=>{
        const dot=$('leader').querySelector('circle');
        for(const dy of [0,10,-10,20,-20,30,-30,50,-50]) {
          for(const dx of [0,-24,24,-60,60,-96]) {
            const x=Math.floor(dot.cx.baseVal.value)+dx, y=Math.floor(dot.cy.baseVal.value)+dy;
            if(document.elementFromPoint(x,y)===canvas && renderer(true,x,y,false)===payload)
              return [x,y];
          }
        }
    }""")
    assert point, "No pickable board near the reset prompt"
    page.mouse.click(*point)
    wait(page, "selected===payload && !editor.hidden && !dirty")
    tip = page.evaluate("""()=>{
        const dot=$('leader').querySelector('circle');
        return [dot.cx.baseVal.value,dot.cy.baseVal.value];
    }""")
    assert math.dist(tip, point) <= 1.5, (tip, point)
    page.locator("#request").fill("Change this binding")
    job = download(page, "#handoff")
    assert job["pointSource"] == "pickedSurface" and job["part"] == "board"
    assert job["lockParts"] == ["wall brackets"]
    board = next(p for p in scene["parts"] if p["name"] == "board")
    assert on_surface(job["pointM"], board["shape"]), job
    page.locator("#request").fill("make this black")
    page.locator("#try").click()
    page.locator("#try").click()
    board["color"] = "#1B1B1B"
    assert download(page, "#saveScene") == scene
    page.keyboard.press("Escape")
    wait(page, "editor.hidden && !dirty")


def check_path(page, part):
    # Sample the WebGL interpolation on a clock unrelated to the solver's.
    points = part["shape"]["positions"]
    center, floor, drop, poses = page.evaluate("""()=>{
        const end=mount.drop.landingKeys.at(-1)[0];
        const times=Array.from({length:121},(_,i)=>i*end/120);
        times.push(mount.drop.impactS);
        return [payload.center,mount.room.floor,mount.drop,
          times.map(t=>[t,flightPose(t).dy,flightPose(t).angle])];
    }""")
    yz = {(y-center[1],z-center[2]) for _,y,z in points}
    top = page.evaluate("mount.offsetsM[1][1]")
    for t, dy, a in poses:
        c, s = math.cos(a), math.sin(a)
        gap = center[1]+dy-floor+min(y*c-z*s for y,z in yz)
        assert gap >= -1e-6, (t, gap)
        if t <= drop["impactS"]:
            assert abs(dy-(top-4.905*t*t)) < 1e-6
            assert abs(a-drop["spinRadS"]*t) < 1e-6
    assert abs(gap) < 1e-6  # The additional sample is exactly at first contact.


def exercise(page, bundle, mobile):
    open_view(page, bundle/"viewer.html")
    get = page.locator
    assert page.evaluate("mount.drop && mounting")
    # Skip the already tested lift. Use real elapsed time for the release.
    get("#action").click()
    wait(page, "seconds===mount.durationS && !playing && !dirty")
    page.emulate_media(reduced_motion="no-preference")
    get("#viewport").press("Home")
    wait(page, "action.innerText.startsWith('Tug') && !dirty")
    check_framing(page)
    page.evaluate("""()=>{
        const drawFrame=renderer;
        window.drift=0;
        renderer=(...args)=>{
          const hit=drawFrame(...args);
          for(const p of parts) if(p!==payload)
            drift=Math.max(drift, Math.hypot(...sub(p.moved,p.center)),Math.abs(p.tilt||0));
          return hit;
        };
    }""")
    if mobile:
        get("#action").tap()
    else:
        page.mouse.move(680, 280)
        page.mouse.down()
        page.mouse.move(680, 20)
        wait(page, "pull?.amount===mount.offsetsM[1][1] && !dirty")
        page.mouse.up()
    wait(page, "fallen && !pull && !dirty")
    name = "cabinet" if mobile else "board"
    assert get("#action").inner_text() == f"Reset the {name}"
    scene = json.loads((bundle/"source.json").read_bytes())
    part = next(p for p in scene["parts"] if p["name"] == name)
    check_path(page, part)
    angle, center, moved, floor = page.evaluate(
        "[payload.tilt,payload.center,payload.moved,mount.room.floor]")
    # Measure the bottom of the actual rotated mesh, independent of the solver.
    gap = min(moved[1]+math.cos(angle)*(y-center[1])-math.sin(angle)*(z-center[2])-floor
              for _, y, z in part["shape"]["positions"])
    print(name, "tilt degrees", math.degrees(angle), "floor gap mm", gap*1000)
    assert abs(angle) > .1 and abs(gap) < .001
    if not mobile:
        edit_fallen(page, scene)
        page.keyboard.down("Shift")
        page.mouse.move(75, 130)
        page.mouse.down()
        page.mouse.move(92, 120)
        page.mouse.up()
        page.keyboard.up("Shift")
        get("#viewport").press("-")
        wait(page, "panX!==0 && zoom<1 && !dirty && !pin.classList.contains('moving')")
        camera = page.evaluate("[yaw,pitch,zoom,panX,panY]")
        get("#action").click()
        wait(page, "!fallen && !pull && !dirty")
        assert page.evaluate("[yaw,pitch,zoom,panX,panY]") == camera
        assert page.evaluate("!payload.tilt && payload.moved.every((v,i)=>v===payload.center[i])")
        get("#viewport").press("Home")
        wait(page, "zoom===1 && !dirty")
        get("#action").click()
        wait(page, "fallen && !pull && !dirty")
        assert page.evaluate("[payload.tilt,payload.moved]") == [angle, moved]
    get("#restart").click()
    wait(page, "!fallen && !pull && !seconds && !dirty")
    assert page.evaluate("!payload.tilt && Math.abs(payload.moved[1]-payload.half[1]-mount.room.floor)<1e-6")
    assert page.evaluate("drift===0 && canvas.getContext('webgl').getError()===0")


def main(root):
    binary = str(Path(sys.argv[1]).resolve())
    errors = []
    with sync_playwright() as pw:
        browser = pw.chromium.launch(executable_path=os.getenv("CHROMIUM"),
                                     args=["--enable-unsafe-swiftshader"])
        for name, mobile in [("board", False), ("shelf", True)]:
            model, bundle = root/name, root/(name+"-room")
            subprocess.run([sys.executable, "-B", f"examples/disassembly/{name}.py", model],
                           check=True)
            subprocess.run([binary, "disassemble", model/"scene.json", "--plan",
                            model/"mount.json", "-o", bundle], check=True, capture_output=True)
            size = dict(width=390, height=780) if mobile else dict(width=890, height=720)
            page = browser.new_page(viewport=size, has_touch=mobile, reduced_motion="reduce")
            page.set_default_timeout(90000)
            page.on("pageerror", lambda err: errors.append(str(err)))
            page.on("request", lambda r: errors.append(r.url) if r.url.startswith("http") else None)
            exercise(page, bundle, mobile)
            page.close()
        browser.close()
    assert not errors, errors


if __name__ == "__main__":
    with tempfile.TemporaryDirectory() as temp:
        main(Path(temp))
