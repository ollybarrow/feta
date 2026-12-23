function magnify(factor,x=0,y=0) {
  if(presenting) cameraChanged();
  const prev=zoom;
  zoom=clamp(zoom*factor,.25,8);
  panX=x+(panX-x)*zoom/prev;
  panY=y+(panY-y)*zoom/prev;
  draw();
}
$('plus').onclick=()=>magnify(1.25);
$('minus').onclick=()=>magnify(.8);
$('reset').onclick=()=>{yaw=.68; pitch=.43; zoom=1; panX=panY=0; draw()};
$('paths').onclick=()=>{
  paths=!paths;
  $('paths').setAttribute('aria-pressed',paths);
  draw();
};
canvas.onkeydown=e=>{
  switch(e.key) {
    case 'ArrowLeft': yaw-=.14; break;
    case 'ArrowRight': yaw+=.14; break;
    case 'ArrowUp': pitch=Math.min(Math.PI/2,pitch+.14); break;
    case 'ArrowDown': pitch=Math.max(-Math.PI/2,pitch-.14); break;
    case '+': case '=': magnify(1.25); break;
    case '-': magnify(.8); break;
    case 'Home': return (presenting ? $('homeView') : $('reset')).click();
    default: return;
  }
  e.preventDefault();
  if(presenting) cameraChanged();
  draw();
};
canvas.addEventListener('wheel',e=>{
  e.preventDefault();
  magnify(Math.exp(-clamp(e.deltaY,-180,180)*.002),e.offsetX-canvas.clientWidth/2,e.offsetY-canvas.clientHeight/2);
},{passive:false});
const fingers=new Map();
const separation=()=>Math.max(1,Math.hypot(...sub(...fingers.values())));
let clickStart;
canvas.onpointerdown=e=>{
  if(presenting) setSpin(false);
  canvas.setPointerCapture(e.pointerId);
  fingers.set(e.pointerId,[e.clientX,e.clientY]);
  if(fingers.size===1) startTug(e); else releaseTug(false);
  clickStart=fingers.size===1?[e.clientX,e.clientY]:null;
};
canvas.onpointermove=e=>{
  const prev=fingers.get(e.pointerId);
  if(!prev) {
    if(presenting && e.pointerType==='mouse') hoverAt(e);
    return;
  }
  const point=[e.clientX,e.clientY];
  if(clickStart && Math.hypot(...sub(point,clickStart))<4) return;
  clickStart=null;
  if(tug(e)) {fingers.set(e.pointerId,point);return;}
  if(presenting) cameraChanged();
  const old=fingers.size===2?separation():0;
  fingers.set(e.pointerId,point);
  if(old || e.shiftKey) {
    panX+=(point[0]-prev[0])/(old?2:1);
    panY+=(point[1]-prev[1])/(old?2:1);
    if(old) magnify(separation()/old);
    draw();
  } else if(fingers.size===1) {
    yaw-=(point[0]-prev[0])*.008;
    pitch=clamp(pitch+(point[1]-prev[1])*.008,-Math.PI/2,Math.PI/2);
    draw();
  }
};
canvas.onpointerup=e=>{
  fingers.delete(e.pointerId);
  releaseTug(!clickStart);
  if(mounting && !clickStart) draw();
  if(clickStart && renderer) {
    const box=canvas.getBoundingClientRect();
    const hit=renderer(true,e.clientX-box.left,e.clientY-box.top);
    if(presenting) {
      clickStart=null;
      pickPart(hit);
      return;
    }
    select(hit);
    renderer(false);
    if(selected) selected.row.scrollIntoView({block:'nearest'});
  }
  clickStart=null;
};
canvas.onlostpointercapture=canvas.onpointercancel=e=>{fingers.delete(e.pointerId);clickStart=null;releaseTug(false);if(mounting) draw()};
function unavailable() {
  if(presenting) setPresentation(false);
  $('mount').hidden=$('enter').hidden=true;
  renderer=null;
  canvas.style.display=overlay.style.display='none';
  $('camera').style.display='none';
  $('fallback').hidden=false;
}
canvas.addEventListener('webglcontextlost',unavailable);
try { renderer=initRenderer() }
catch (e) { console.warn(e); unavailable() }
if(renderer) {
  $('enter').hidden=false;
  $('mount').hidden=!payload;
  if(payload && !['#present','#details'].includes(location.hash)) setPresentation(true,true);
  else if(!count || location.hash==='#present') setPresentation(true);
}
new ResizeObserver(draw).observe($('stage'));
update();
