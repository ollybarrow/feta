"""Measure a real mounted viewer at normal speed. Pass a Ridge viewer.html."""

from pathlib import Path
import json
import os
import statistics
import sys

from browser import measure, open_view, sync_playwright, wait


def check_framing(page):
    # Sweep the tilted bounding box at the home view independently of rAF.
    # Even a dropped frame at first impact must not hide a framing error.
    top, bottom, dock = page.evaluate("""()=>{
        const w=canvas.clientWidth, h=canvas.clientHeight;
        const right=[Math.cos(yaw),0,-Math.sin(yaw)];
        const eye=[Math.sin(yaw)*Math.cos(pitch),Math.sin(pitch),Math.cos(yaw)*Math.cos(pitch)];
        const up=cross(eye,right), axes=[right,up,eye];
        const {impactS,landingKeys}=mount.drop;
        const end=Math.max(impactS+.45,landingKeys.at(-1)[0]);
        let top=h,bottom=0;
        for(let i=0;i<=120;i++) {
          pull={drop:true,paused:true,elapsed:i*end/120,launch:0};
          const {mid,scale}=mountFrame(axes,w,h);
          const y=h/2+(mid[1]-dot(payload.moved,up))*scale;
          const span=dot(payload.half,abs(turnX(up,-payload.tilt)))*scale;
          top=Math.min(top,y-span);
          bottom=Math.max(bottom,y+span);
        }
        pull=null;
        mountFrame(axes,w,h);
        return [top,bottom,$('dock').getBoundingClientRect().top];
    }""")
    print('drop bounds', top, bottom, 'dock starts at', dock)
    assert 0 < top < bottom < dock


def playback(page, phase, trigger, done):
    # Watch completed draws. Avoid an external poll on each animation frame.
    samples = page.evaluate("""()=>new Promise((resolve,reject)=>{
        const old=renderer, start=performance.now(), samples=[];
        const timer=setTimeout(()=>reject(new Error('animation timed out')),30000);
        renderer=(...args)=>{
          const result=old(...args);
          if(!args[0]) {
            const ms=performance.now()-start;
            const fixed=parts.every(p=>p===payload ||
                p.moved.every((v,k)=>v===p.center[k]));
            samples.push([ms,seconds,yaw,payload.tilt||0,fixed,overlay.width]);
            if("""+done+""") {
              clearTimeout(timer);
              renderer=old;
              resolve(samples);
            }
          }
          return result;
        };
        """+trigger+"""
    })""")
    assert all(sample[4] for sample in samples), phase
    times = [entry[0] for entry in samples]
    gaps = [y-x for x, y in zip(times, times[1:])]
    assert gaps, (phase, samples)
    metrics = dict(phase=phase, frames=len(times), seconds=round(times[-1]/1000, 3),
                   fps=round(1000*len(times)/times[-1], 1),
                   medianMs=round(statistics.median(gaps), 1),
                   p95Ms=round(sorted(gaps)[int(len(gaps)*.95)], 1),
                   firstMs=round(times[0], 1), width=samples[len(samples)//2][5])
    print(json.dumps(metrics), flush=True)
    return samples


def exercise(page, path):
    open_view(page, path)
    measure(page, "#viewport", [0, 0, 890, 720])
    print(page.evaluate("""()=>{
      const gl=canvas.getContext('webgl');
      const debug=gl.getExtension('WEBGL_debug_renderer_info');
      return gl.getParameter(debug?.UNMASKED_RENDERER_WEBGL||gl.RENDERER);
    }"""))
    hang = playback(page, "hang", "action.click()", "!playing")
    assert hang[-1][1] == 9.3 and all(a[1] <= b[1] for a, b in zip(hang, hang[1:]))
    assert page.locator("#action").inner_text() == "Tug the board"
    wait(page, "!dirty")
    turn = playback(page, "orbit", "$('spin').click()", "ms>=3500")
    assert turn[-1][2] > turn[0][2]
    page.evaluate("()=>{setSpin(false);resetCamera()}")
    wait(page, "!dirty && !rotating")
    fall = playback(page, "drop", "action.click()", "fallen")
    assert abs(fall[-1][3]) > 1
    wait(page, "!dirty")
    assert page.locator("#action").inner_text() == "Reset the board"
    assert page.evaluate("""canvas.width===overlay.width && canvas.height===overlay.height &&
        canvas.getContext('webgl').getError()===0""")


if __name__ == "__main__":
    with sync_playwright() as pw:
        browser = pw.chromium.launch(executable_path=os.getenv("CHROMIUM"),
                                     args=["--enable-unsafe-swiftshader"])
        print("Chromium", browser.version)
        page = browser.new_page(viewport=dict(width=890, height=720), reduced_motion="no-preference")
        errors = []
        page.on("pageerror", lambda error: errors.append(str(error)))
        exercise(page, Path(sys.argv[1]))
        browser.close()
        assert not errors, errors
