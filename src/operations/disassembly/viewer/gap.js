// The gap belongs to the two complete parts. Their original clicked marks
// still determine the signed offsets in a saved placement request.
const gapInput=$('gapTarget'), gapAxes=['gapX','gapY','gapZ'].map($);
function gapPending(busy) {
  const gap=placement.gap;
  const value=gapInput.valueAsNumber;
  const valid=Number.isFinite(value) && value>=0 && value<=1e6;
  const locked=busy || placement.before || !gap.result;
  gapInput.disabled=locked || gap.axis===-1;
  gapAxes.forEach((button,i)=>{
    button.disabled=locked || !gap.directions[i];
    button.setAttribute('aria-pressed',gap.axis===i);
  });
  $('gapApply').disabled=locked || gap.axis===-1 || !valid;
  $('placeScene').disabled=$('placeRequest').disabled=busy || gap.pending || !placement.ready;
  if(gap.pending && !busy)
    placeStatus(valid?'Choose Set gap to preview this target.':'Enter a gap from 0 to 1,000,000 mm.',!valid);
}

function refreshGap(valid) {
  const {gap,shift,before,ready,surfaceGapMm}=placement;
  gap.job=null;
  $('gapMode').setAttribute('aria-pressed',gap.open);
  $('offsetMode').setAttribute('aria-pressed',!gap.open);
  $('gapMode').disabled=!valid;
  $('gapFields').hidden=$('gapRead').hidden=!gap.open;
  $('offsetFields').hidden=$('placeAlign').hidden=gap.open;
  if(!gap.open) return;
  hideHandles();
  gap.pending=false;
  gap.result=null;
  try {
    gap.pair??=gapPair(marks[0].p,marks[1].p);
    gap.result=gap.pair.measure(shift);
    gap.directions=gap.pair.directions(shift);
    const distances=gap.directions.map(d=>d?.space??-1);
    if(!gap.directions[gap.axis])
      gap.axis=distances.some(v=>v>=0)?distances.indexOf(Math.max(...distances)):-1;
    const mm=gap.result.mm, label=dimNumber(mm);
    $('gapRead').textContent=label+' mm';
    $('gapRead').classList.toggle('contact',mm<.0005);
    gapInput.value=ready && surfaceGapMm!==undefined?surfaceGapMm:label;
    if(!before) {
      if(mm<.0005) placeStatus('Near zero · Possible contact or intersection.');
      else if(gap.axis===-1) placeStatus('Measure only · Bounds overlap on all axes.');
      else placeStatus('Nearest surfaces · '+marks[0].p.name+' ↔ '+marks[1].p.name);
    }
  } catch(error) {
    gapInput.value='';
    $('gapRead').textContent='Unavailable';
    placeStatus(error.message,true);
  }
  gapPending(false);
}

function toggleGap(open) {
  if(placement.gap.open===open) return;
  placement.gap.open=open;
  updatePlacement();
}
$('gapMode').onclick=()=>toggleGap(true);
$('offsetMode').onclick=()=>toggleGap(false);
gapAxes.forEach((node,i)=>node.onclick=()=>{
  placement.gap.axis=i;
  gapPending(false);
});
gapInput.oninput=()=>{
  placement.gap.pending=true;
  gapPending(false);
};
gapInput.onkeydown=e=>{
  if(e.key==='Enter') {
    e.preventDefault();
    $('gapApply').click();
  }
};
$('gapApply').onclick=async ()=>{
  const {gap,shift,initial,target}=placement;
  const requested=gapInput.valueAsNumber, axis=gap.axis;
  const job=gap.job={};
  const active=()=>placement?.gap===gap && gap.job===job;
  gapPending(true);
  placeStatus('Finding the nearest surfaces…');
  try {
    const best=await solveGap(gap.pair,shift,axis,requested,gap.result,active);
    if(!active()) return;
    const values=[...target];
    values[axis]=initial[axis]+best.shift[axis]*1000;
    if(Math.abs(values[axis])>1e6) throw Error('Result exceeds the XYZ offset limit.');
    setOffsets(values,requested);
    if(!placement.ready) placeStatus('Already at this gap.');
    canvas.focus({preventScroll:true});
  } catch(error) {
    if(!active()) return;
    gapPending(false);
    placeStatus(error.message,true);
  }
};
