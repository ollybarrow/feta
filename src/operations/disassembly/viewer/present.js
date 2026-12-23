// Presentation shares the verified step order, pose and camera with inspection.
let presenting=false, hoverPart=null, rotating=false, hoverFrame=0;
let targetStep=0, pausedStep=null, spinTime=0, fadeTimer;
const reduced=matchMedia('(prefers-reduced-motion: reduce)');
const pin=$('pin'), action=$('action'), watch=$('watch');
function setSpin(on) {
  const wasRotating=rotating;
  rotating=on;
  spinTime=performance.now();
  $('spin').setAttribute('aria-pressed',on);
  $('spin').lastElementChild.textContent=on?'Pause':'Rotate';
  if(on) cameraChanged(false);
  else if(wasRotating) pin.classList.remove('moving');
  draw();
}
function cameraChanged(stop=true) {
  if(stop && rotating) setSpin(false);
  $('orbit').classList.add('moved');
  clearHover();
  pin.classList.add('moving');
  clearTimeout(fadeTimer);
  if(!rotating) fadeTimer=setTimeout(revealPin,450);
}
function revealPin() {
  // A slow WebGL frame can delay the start of the opacity transition.
  if(pin.getAnimations?.().some(a=>a.playState==='running')) {
    fadeTimer=setTimeout(revealPin,60);
  } else pin.classList.remove('moving');
}
function resetCamera() {
  setSpin(false);
  clearHover();
  yaw=count===1 ? .28 : .62;
  pitch=count===1 ? .22 : .48;
  if(mounting) mountAngles();
  zoom=1;
  panX=panY=0;
  $('orbit').classList.remove('moved');
  clearTimeout(fadeTimer);
  pin.classList.remove('moving');
  draw();
}
$('mount').onclick=()=>setPresentation(true,true);
$('enter').onclick=()=>setPresentation(true);
$('details').onclick=$('inspect').onclick=()=>setPresentation(false);
$('homeView').onclick=resetCamera;
$('spin').onclick=()=>setSpin(!rotating);
$('restart').onclick=()=>{
  if(mounting) return rewindMount();
  pausedStep=null;
  closeEditor();
  resetCamera();
  jump(count);
};
document.addEventListener('keydown',e=>{
  if(presenting && e.key==='Escape') {
    if(checking || comparing) switchStation('build');
    else if(station==='build' && narrow.matches && !tray.hidden) $('hideParts').click();
    else if(inset) switchStation('build');
    else if(editor.hidden) setPresentation(false);
    else closeEditor();
  }
});
function clearHover() {
  cancelAnimationFrame(hoverFrame);
  clearTag();
  hoverPart=null;
  canvas.style.cursor='';
}
function hoverAt(e) {
  cancelAnimationFrame(hoverFrame);
  hoverFrame=requestAnimationFrame(()=>{
    if(!presenting || inset || station==='guide' || !renderer || playing || rotating || pull || fingers.size) return;
    const hit=renderer(true,e.offsetX,e.offsetY,false);
    if(checking && !checkedPart(hit)) {clearHover();draw();return}
    if(!checking && !comparing && station==='build' && editor.hidden) tagPart(hit,e.clientX,e.clientY);
    if(hit!==hoverPart) {
      hoverPart=hit;
      canvas.style.cursor=hit?'pointer':'';
      draw();
    }
  });
}
canvas.addEventListener('pointerleave',()=>{clearHover();draw()});
function pickPart(hit) {
  if(checking) {
    if(checkedPart(hit)) showCheck(checks.findIndex(c=>c.name===hit.name));
    return;
  }
  pausedStep=null;
  clearHover();
  closeEditor();
  playing=0;
  selected=hit;
  if(hit) openEditor(hit);
  update();
}
function moveTo(t) {
  closeEditor();
  clearHover();
  pausedStep=null;
  targetStep=t;
  playing=Math.sign(t-time);
  last=performance.now();
  update();
}
watch.onclick=()=>{
  if(mounting) return toggleMount();
  if(playing) {
    pausedStep=targetStep;
    playing=0;
    update();
  } else if(pausedStep!==null) moveTo(pausedStep);
  else {
    closeEditor();
    selected=null;
    moveTo(time===count?0:count);
  }
};
document.addEventListener('visibilitychange',()=>{spinTime=performance.now()});
function advanceView(now) {
  if(pull) advanceTug(now);
  if(rotating) {
    yaw+=Math.max(0,now-spinTime)*.00048;
    spinTime=now;
    draw();
  }
  if(station==='guide') return advanceGuide(now);
  if(playing) {
    if(mounting) return advanceMount(now);
    const dt=clamp(now-last,0,500)/500;
    time+=playing*Math.min(dt,Math.abs(targetStep-time));
    last=now;
    if(reduced.matches || Math.abs(time-targetStep)<1e-6) {
      time=targetStep;
      playing=0;
    }
    update();
  }
}
function activePart() {
  if(mounting) return selected || payload;
  return selected || lookup.get(steps[Math.max(0,Math.ceil(time)-1)]?.part);
}
$('partAction').onclick=action.onclick=e=>{
  const p=activePart();
  if(mounting && p===payload && !playing) return mountAction(e.currentTarget);
  if(!p?.move || playing || mounting) return;
  selected=p;
  moveTo(time>p.order?p.order:p.order+1);
};
function positionPanel(panel,x,y) {
  const w=panel.offsetWidth, h=panel.offsetHeight;
  const bench=station==='build';
  const rect=canvas.getBoundingClientRect();
  x+=rect.left;
  y+=rect.top;
  const left=clamp(x-w/2,rect.left+6,innerWidth-w-6);
  const limit=(window.visualViewport?.height||innerHeight)-78-h;
  const gap=fallen && panel===action?84:32;
  const min=bench?rect.top+8:48;
  const top=clamp(y-h-gap>min?y-h-gap:y+gap,Math.min(min,Math.max(0,limit)),Math.max(0,limit));
  panel.style.left=left+'px';
  panel.style.top=top+'px';
  const line=$('leader').firstElementChild, dot=line.nextElementSibling;
  line.setAttribute('x1',x);
  line.setAttribute('y1',y);
  line.setAttribute('x2',clamp(x,left+10,left+w-10));
  line.setAttribute('y2',top+h/2);
  dot.setAttribute('cx',x);
  dot.setAttribute('cy',y);
}
function placeAction(project) {
  if(inset) return miniControls();
  if(station==='build' && editor.hidden) { pin.hidden=true; return; }
  const title=playing?'Pause':pausedStep!==null?'Resume':mounting?mountTitle():time===count?'Reassemble':'Disassemble';
  if(watch.title!==title) {
    watch.title=title;
    watch.setAttribute('aria-label',title);
    watch.querySelector('path').setAttribute('d',title==='Pause'?'M7 5v14M17 5v14':'M6 4l13 8-13 8Z');
  }
  const p=activePart();
  const editing=!editor.hidden;
  const movable=station!=='build' && (mounting?p===payload:!!p?.move);
  pin.hidden=playing!==0 || !p || (!editing && (!movable || dropping()));
  if(pin.hidden || (rotating && !editing)) return;
  const point=p.pin?pointOnPart(p,p.pin):p.moved;
  const [x,y]=project(mounting && !editing?mountPin():point);
  action.hidden=editing;
  $('partAction').hidden=!movable || dropping();
  if(movable) {
    const back=time>p.order;
    const verb=mounting?mountLabel():back?'Fit':'Remove';
    const text=actionText(p,verb);
    if(action.lastChild.textContent!==text) action.lastChild.textContent=text;
    if($('partAction').textContent!==verb) $('partAction').textContent=verb;
  }
  positionPanel(editing?editor:action,x,y);
}
window.visualViewport?.addEventListener('resize',draw);
