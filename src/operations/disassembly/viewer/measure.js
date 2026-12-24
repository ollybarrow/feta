// Callipers use the current assembled mesh, independent of inspection pins,
// comparison geometry, presentation effects and the disassembly timeline.
const caliper=$('caliper'), marks=[];
let measuring=false, snapEnabled=true, storedPose, probeCursor, probeHit;
function resetProbe() {
  probeHit=probeCursor=null;
  cancelAnimationFrame(hoverFrame);
  draw();
}
function startMeasure(keyboard=false) {
  if(station!=='build' || checking || comparing || measuring || !renderer) return;
  closeEditor();
  clearHover();
  setSpin(false);
  storedPose={time,selected};
  time=0;
  selected=null;
  measuring=true;
  if(narrow.matches) setTray(false);
  document.body.classList.add('measuring');
  caliper.hidden=false;
  clearMarks();
  update();
  if(keyboard) cursorStep(0,0);
}
function endMeasure() {
  if(!measuring) return;
  clearHover();
  closeRow();
  finishPlacement();
  measuring=false;
  for(const part of parts) if(part.geometry) probeCache.delete(part.geometry.xyz);
  ({time,selected}=storedPose);
  marks.length=0;
  caliper.hidden=true;
  document.body.classList.remove('measuring');
  canvas.focus({preventScroll:true});
  update();
}
function clearMarks() {
  finishPlacement();
  marks.length=0;
  resetProbe();
  $('dimensionRequest').value='';
  $('dimensionForm').hidden=true;
  $('requestMeasure').setAttribute('aria-expanded',false);
  measureInfo();
  canvas.focus({preventScroll:true,focusVisible:false});
}
$('measure').onclick=e=>startMeasure(!e.detail);
$('closeMeasure').onclick=endMeasure;
$('clearMeasure').onclick=clearMarks;
$('snap').onclick=()=>{
  snapEnabled=!snapEnabled;
  $('snap').setAttribute('aria-pressed',snapEnabled);
  resetProbe();
  measureInfo();
  canvas.focus({preventScroll:true,focusVisible:false});
};
function hoverProbe(e) {
  if(fingers.size || rotating || marks.length===2) return;
  if(rowEdit) {
    hoverPart=renderer(true,e.offsetX,e.offsetY,false);
    draw();
    return;
  }
  probeCursor=null;
  probeHit=renderer(true,e.offsetX,e.offsetY,'probe');
  draw();
}
function pickMeasure(x,y) {
  if(rowEdit) return chooseRowPart(renderer(true,x,y,false));
  if(marks.length===2 || !renderer) return;
  const hit=renderer(true,x,y,'probe');
  resetProbe();
  if(!hit) {
    $('measureHint').textContent='Pick a visible surface on the model.';
    return;
  }
  marks.push(hit);
  measureInfo();
}
function cursorStep(dx,dy) {
  const w=canvas.clientWidth,h=canvas.clientHeight;
  const [x,y]=probeCursor||[w/2,h/2];
  probeCursor=[clamp(x+dx,0,w-1),clamp(y+dy,0,h-1)];
  probeHit=renderer(true,...probeCursor,'probe');
  draw();
}
function measureKey(e) {
  if(e.altKey || e.ctrlKey || e.metaKey || station!=='build' || checking || comparing) return false;
  if(e.key.toLowerCase()==='m') {
    if(!e.repeat) measuring?endMeasure():startMeasure(true);
  } else if(!measuring) return false;
  else if(rowEdit) {
    if(e.key==='Backspace' || e.key==='Delete') $('rowClear').click();
    else return false;
  }
  else if(e.key==='Backspace' || e.key==='Delete') placement?resetPlacement():clearMarks();
  else if(marks.length===2) return false;
  else if(e.key==='Enter') {
    if(!probeCursor) cursorStep(0,0);
    if(!e.repeat) pickMeasure(...probeCursor);
  } else {
    const step={ArrowLeft:[-1,0],ArrowRight:[1,0],ArrowUp:[0,-1],ArrowDown:[0,1]}[e.key];
    if(!step) return false;
    cursorStep(...step.map(v=>v*(e.shiftKey?10:1)));
  }
  e.preventDefault();
  return true;
}

function measurement() {
  const points=marks.map(({p,pointM,kind})=>({name:p.name,pointM,kind}));
  const deltaMm=sub(points[1].pointM,points[0].pointM).map(x=>x*1000);
  return {points,deltaMm,distanceMm:Math.hypot(...deltaMm)};
}
$('saveChecks').onclick=()=>{
  const groups=new Map();
  for(const {p,pointM} of marks) {
    if(!groups.has(p)) groups.set(p,{name:p.name,unit:'mm',tolerance:0.1,points:[]});
    groups.get(p).points.push(pointM.map(x=>x*1000));
  }
  download('checks.json',{checks:[...groups.values()]});
  $('measureHint').textContent='Saved two surface points at 0.1 mm tolerance.';
};
$('requestMeasure').onclick=()=>{
  const form=$('dimensionForm');
  form.hidden=!form.hidden;
  $('requestMeasure').setAttribute('aria-expanded',!form.hidden);
  if(!form.hidden) {
    $('changeTarget').textContent='Edit '+marks[1].p.name+' · Lock all other parts';
    $('dimensionRequest').focus();
  }
};
$('dimensionForm').onsubmit=e=>{
  e.preventDefault();
  const instruction=$('dimensionRequest').value.trim();
  if(!instruction) return $('dimensionRequest').focus();
  const {p,pointM}=marks[1];
  download('change-request.json',{
    scene:source.name,part:p.name,instruction,pointM,pointSource:'measurement',
    lockParts:parts.filter(q=>q!==p).map(q=>q.name),measurement:measurement()
  });
  $('measureHint').textContent='Share the saved request with your agent and the source scene.';
};
