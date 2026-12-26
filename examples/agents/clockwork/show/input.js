import * as T from 'three';

export function controls(canvas,camera,model,actions) {
  const pointer=new T.Vector2(), ray=new T.Raycaster(), contacts=new Map();
  const home={yaw:.55,pitch:.29,zoom:1};
  const view={...home};
  let drag=null, rotating=false;
  const el=id=>document.getElementById(id);

  function orbit(on) {
    rotating=on;
    el('rotate').setAttribute('aria-pressed',String(on));
    el('reset').hidden=false;
    actions.redraw();
  }
  function reset() {
    orbit(false);
    Object.assign(view,home);
    actions.center();
    el('reset').hidden=true;
  }
  function hit(e) {
    pointer.set(e.clientX/innerWidth*2-1,1-e.clientY/innerHeight*2);
    ray.setFromCamera(pointer,camera);
    return ray.intersectObject(model,true).some(h=>h.object.visible);
  }
  function gap() {
    const [a,b]=contacts.values();
    return Math.hypot(a.clientX-b.clientX,a.clientY-b.clientY);
  }
  function zoom(factor) {
    view.zoom=T.MathUtils.clamp(view.zoom*factor,.6,3);
    orbit(false);
  }
  el('rotate').onclick=()=>orbit(!rotating);
  el('reset').onclick=reset;
  canvas.onwheel=e=>{e.preventDefault(); zoom(Math.exp(-.001*e.deltaY));};
  canvas.onpointerdown=e=>{
    canvas.setPointerCapture(e.pointerId);
    contacts.set(e.pointerId,e);
    const roll=contacts.size===1 && !actions.building() && hit(e);
    drag={roll,since:e.timeStamp,travel:0,net:0,velocity:0};
    if (roll) {
      actions.hold();
      if (rotating) orbit(false);
    } else orbit(false);
  };
  canvas.onpointermove=e=>{
    if (!contacts.has(e.pointerId)) return;
    const pinch=contacts.size===2, prev=contacts.get(e.pointerId);
    const before=pinch?gap():0;
    contacts.set(e.pointerId,e);
    if (pinch) { if (before>0) zoom(gap()/before); return; }
    const dx=e.clientX-prev.clientX, dy=e.clientY-prev.clientY;
    if (!drag.roll) {
      view.yaw-=dx*.008;
      view.pitch=T.MathUtils.clamp(view.pitch+dy*.007,.03,1.44);
      actions.redraw();
      return;
    }
    const mm=(dx*Math.cos(view.yaw)+dy*Math.sin(view.yaw)*Math.sin(view.pitch))*actions.scale();
    drag.travel+=Math.abs(mm);
    drag.net+=mm;
    drag.velocity=T.MathUtils.clamp(mm*1000/Math.max(12,e.timeStamp-prev.timeStamp),-500,500);
    actions.push(mm,drag.net);
  };
  canvas.onpointerup=canvas.onpointercancel=canvas.onlostpointercapture=e=>{
    const prev=contacts.get(e.pointerId);
    if (!prev || !contacts.delete(e.pointerId) || contacts.size) return;
    if (drag.roll && e.type==='pointerup') {
      const tap=drag.travel<2 && e.timeStamp-drag.since<350;
      actions.coast(tap ? 475 : e.timeStamp-prev.timeStamp<=100 ? drag.velocity : 0);
    }
    drag=null;
    actions.redraw();
  };
  window.onkeydown=e=>{
    if (e.code==='Space' && e.target.tagName!=='BUTTON') { e.preventDefault(); actions.toggle(); }
    if (['ArrowLeft','ArrowRight'].includes(e.key)) {
      e.preventDefault();
      actions.move(e.key==='ArrowLeft'?-1:1);
    }
  };
  return {
    view,reset,
    tick(dt) {
      if (rotating) {view.yaw+=dt*.57; actions.redraw();}
    },
    get busy() { return drag!==null || rotating; },
    get held() { return !!drag?.roll; }
  };
}
