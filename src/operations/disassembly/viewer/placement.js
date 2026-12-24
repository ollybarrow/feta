// A preview is disposable. Keep every mark, editable definition, verification
// result and animation in its original coordinates until a new file is opened.
const placementPanel=$('placement'), placeInputs=['offsetX','offsetY','offsetZ'].map($);
let placement=null;
$('placeB').onclick=()=>{
  const {deltaMm}=measurement(), part=marks[1].p;
  setSpin(false);
  clearHover();
  placement={part,initial:deltaMm,gap:{open:false}};
  $('placeTitle').textContent='Move '+part.name;
  $('placeTitle').title=part.name;
  caliper.hidden=true;
  placementPanel.hidden=false;
  resetPlacement();
  canvas.focus({preventScroll:true});
};
function finishPlacement() {
  if(!placement) return;
  placement=null;
  hideHandles();
  placementPanel.hidden=true;
  caliper.hidden=false;
  canvas.focus({preventScroll:true});
  draw();
}
function placeStatus(text,error=false) {
  $('placeStatus').textContent=text;
  $('placeStatus').classList.toggle('error',error);
}
function updatePlacement() {
  const {initial,target,before,part}=placement;
  const valid=target.every(n=>Number.isFinite(n) && Math.abs(n)<=1e6);
  const change=sub(target,initial);
  const changed=valid && Math.hypot(...change)>=1e-9;
  placement.shift=changed && !before?change.map(v=>v/1000):zero;
  placement.ready=changed && !before;
  $('placeScene').disabled=$('placeRequest').disabled=!placement.ready;
  $('placeBefore').disabled=!changed;
  $('placeBefore').setAttribute('aria-pressed',before);
  $('placeBefore').textContent=before?'Preview':'Before';
  $('placeAlign').disabled=before;
  $('placeReset').disabled=valid && !changed;
  placeInputs.forEach((field,i)=>{
    field.disabled=before;
    const value=before?initial[i]:target[i];
    if(before || placement.restore) field.value=value===initial[i]?dimNumber(value):value;
  });
  placement.restore=false;
  if(!valid) placeStatus('Enter three offsets within ±1,000,000 mm.',true);
  else if(before) placeStatus('Original position · Choose Preview to resume.');
  else if(!changed) placeStatus('Drag an axis or enter a new offset.');
  else {
    const span=dimNumber(Math.hypot(...target));
    const count=parts.filter(p=>p!==part).length;
    placeStatus(span+' mm span · '+count+' locked · Fit unchecked');
  }
  refreshGap(valid);
  draw();
}
function setOffsets(values,surfaceGapMm) {
  placement.surfaceGapMm=surfaceGapMm;
  placement.target=[...values];
  placement.before=false;
  placement.restore=true;
  updatePlacement();
}
function resetPlacement() {
  setOffsets(placement.initial);
}
$('placeReset').onclick=resetPlacement;
$('placeBack').onclick=finishPlacement;
$('placeAlign').onclick=()=>setOffsets(zero);
$('placeBefore').onclick=()=>{
  placement.before=!placement.before;
  placement.restore=true;
  updatePlacement();
};
placeInputs.forEach((field,i)=>{
  field.oninput=()=>{
    // Preserve full precision on untouched axes, even when labels round to 0.
    placement.surfaceGapMm=undefined;
    placement.target[i]=field.valueAsNumber;
    updatePlacement();
  };
  field.onkeydown=e=>{
    if(e.key==='Enter') {
      e.preventDefault();
      canvas.focus({preventScroll:true});
    }
  };
});
$('placeScene').onclick=()=>{
  if(!placement?.ready) return;
  try {
    download('scene.json',placedScene(source,placement.part.name,placement.shift));
    placeStatus('Saved a preview. Rebuild in Feta to verify fit.');
  } catch(error) {
    placeStatus(error.message,true);
  }
};
$('placeRequest').onclick=()=>{
  if(!placement?.ready) return;
  const {target,part,surfaceGapMm}=placement;
  const instruction=surfaceGapMm!==undefined?
    'Set the surface gap between A and B to '+surfaceGapMm+' mm.':
    'Position B at XYZ offsets of '+target.map(dimNumber).join(', ')+' mm from A.';
  download('change-request.json',{
    scene:source.name,part:part.name,pointSource:'measurement',pointM:marks[1].pointM,
    instruction,lockParts:parts.filter(p=>p!==part).map(p=>p.name),
    measurement:measurement(),placement:{targetDeltaMm:target,surfaceGapMm}
  });
  placeStatus('Verify this request with the original scene in Feta.');
};
