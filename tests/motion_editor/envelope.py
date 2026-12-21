"""Offline review of the Reach 04 keep-out. Supply the Feta binary as argv[1]."""

import json
import os
from pathlib import Path
import tempfile

from playwright.sync_api import expect, sync_playwright

from browser import run


def fixture(root):
    source = Path(__file__).resolve().parents[2] / "examples/motion"
    run(root, "motion-envelope", str(source / "reach.json"), str(source / "reach-motion.json"),
        "--cell", "0.02", "--margin", "0.005", "--part", "Tool *", "-o", "out")
    return root / "out"


def exercise(folder, page):
    errors = []
    page.on("pageerror", lambda error: errors.append(str(error)))
    page.on("request", lambda r: errors.append(r.url) if r.url.startswith("http") else None)
    page.set_default_timeout(120000)
    page.set_content((folder / "review.html").read_text(encoding="utf-8"))
    report = json.loads((folder / "report.json").read_text(encoding="utf-8"))
    get = page.locator

    def pixels(selector):
        # Count nontransparent pixels and compare the rendered frame, including colour.
        return get(selector).evaluate("""canvas=>{
          const gl=canvas.getContext('webgl2');
          const {width:w,height:h}=canvas, data=new Uint8Array(w*h*4);
          gl.readPixels(0,0,w,h,gl.RGBA,gl.UNSIGNED_BYTE,data);
          if(gl.getError()!==gl.NO_ERROR) throw Error('WebGL error');
          let visible=0, sum=0;
          for(let i=0;i<data.length;i+=4){
            if (data[i+3]) visible++;
            sum=(sum+((i+1)*(data[i]+data[i+1]+data[i+2])))>>>0;
          }
          return [visible,sum];
        }""")

    expect(get("#error")).to_be_hidden()
    expect(get("#both")).to_have_attribute("aria-pressed", "true")
    expect(get("#cell")).to_have_text("20 mm")
    expect(get("#margin")).to_have_text("5 mm")
    assert get("#parts li").all_text_contents() == report["parts"]
    model = pixels("#model")
    shell = pixels("#envelope")
    assert model[0] > 0 and shell[0] > 0
    get("#time").evaluate("e=>{ e.value=e.max/2; e.dispatchEvent(new Event('input')); }")
    expect(get("#clock")).to_have_text("2.000 s")
    assert pixels("#model") != model
    assert pixels("#envelope") == shell
    get("#onlyModel").click()
    expect(get("#envelope")).to_be_hidden()
    get("#onlyEnvelope").click()
    expect(get("#model")).to_be_hidden()
    expect(get("#play")).to_be_disabled()
    whole = pixels("#envelope")
    get("#cut").press("Home")
    expect(get("#full")).to_be_enabled()
    cut = pixels("#envelope")
    assert 0 < cut[0] < whole[0]
    get("#full").click()
    assert pixels("#envelope") == whole
    get("#top").click()
    assert pixels("#envelope") != whole

    get("#both").click()
    get("#play").click()
    page.wait_for_function("document.getElementById('time').valueAsNumber>2")
    get("#time").press("Home")
    expect(get("#clock")).to_have_text("0.000 s")
    expect(get("#play")).to_have_attribute("aria-label", "Play")
    page.set_viewport_size({"width": 360, "height": 800})
    get("#fit").click()
    assert page.evaluate("document.documentElement.scrollWidth <= innerWidth")
    expect(get("#error")).to_be_hidden()
    assert not errors, errors


if __name__ == "__main__":
    with tempfile.TemporaryDirectory() as directory, sync_playwright() as p:
        folder = fixture(Path(directory))
        browser = p.chromium.launch(
            executable_path=os.environ.get("CHROMIUM"),
            args=["--enable-unsafe-swiftshader", "--use-angle=swiftshader"],
        )
        exercise(folder, browser.new_page(offline=True, viewport={"width": 1024, "height": 740}))
        browser.close()
        print("Verified 3D layers, playback, section cuts and mobile layout offline.")
