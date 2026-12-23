// The views share the uploaded parts and applied edits. Camera transforms,
// assembly clocks and the selected part belong to the individual workspace.
let station='details', inset=false;
const views=new Map(), stations=$('stations');
const canGuide=!!(count && pass && !blocked.length);
function saveView() {
  if(station==='guide') leaveGuide();
  const drop=dropping()?{...pull,paused:true}:null;
  views.set(comparing?'compare':checking?'checks':station,{time,selected,seconds,fallen,pull:drop,yaw,pitch,zoom,panX,panY,
    pausedStep:playing?targetStep:pausedStep,moved:$('orbit').classList.contains('moved')});
}
function restoreView(view) {
  ({time,selected,seconds,fallen,pull,yaw,pitch,zoom,panX,panY,pausedStep}=view);
  $('orbit').classList.toggle('moved',view.moved);
}
function markStation() {
  document.body.dataset.station=station;
  document.body.classList.toggle('studio',station==='build'||station==='guide'||inset);
  if(inset) benchInfo();
  document.body.classList.toggle('inset',inset);
  document.body.classList.toggle('checking',checking);
  document.body.classList.toggle('comparing',comparing);
  $('toCompare').hidden=!comparison;
  $('toCompare').setAttribute('aria-pressed',comparing);
  $('toChecks').hidden=!verification;
  $('toChecks').setAttribute('aria-pressed',checking);
  $('toSim').hidden=!count;
  $('toGuide').hidden=!canGuide;
  for(const [button,mode] of [['toBuild','build'],['toSim','sim'],['toGuide','guide']])
    $(button).setAttribute('aria-pressed',!comparing && !checking && station===mode);
  $('toSim').title=station!=='sim'?'Simulate':inset?'Expand simulation':'Open small simulation';
}
function switchStation(next,small=false,legacy=false) {
  if(!renderer || (next==='guide' && !canGuide) || (next==='sim' && !count)) return;
  endMeasure();
  closeEditor();
  clearHover();
  fingers.clear();
  clickStart=null;
  saveView();
  const wasMounted=mounting && seconds===mount.durationS;
  playing=0;
  if(small) captureReference();
  const reviewed=checking && next==='build'?selected:null;
  const reviewPart=comparing?lookup.get(compared?.name):null;
  const targetCheck=checkedPart(reviewPart)?checks.findIndex(c=>c.name===reviewPart.name):checkIndex;
  checking=next==='checks';
  comparing=next==='compare';
  station=checking||comparing?'build':next;
  presenting=next!=='details';
  mounting=!!(next==='sim' && payload);
  inset=small;
  document.body.classList.toggle('mount',mounting);
  document.body.classList.toggle('present',presenting);
  markStation();
  pausedStep=pull=null;
  fallen=false;
  seconds=0;
  resetCamera();
  if(legacy) {
    // Detailed inspection and the original Present button share one timeline.
    if(wasMounted) time=0;
    if(mounting) selected=null;
    if(!presenting) $('reset').click();
  } else if(views.has(next)) restoreView(views.get(next));
  else {
    time=next==='build'?0:count;
    selected=null;
  }
  if(reviewPart && next==='build') selected=reviewPart;
  if(reviewed) {
    selected=reviewed;
    pinMeasurement(reviewed);
  }
  if(checking) showCheck(targetCheck);
  if(next==='guide') enterGuide();
  canvas.focus({preventScroll:true,focusVisible:false});
  if(presenting) window.scrollTo(0,0);
  update();
}
function setPresentation(on,room=false) {
  const mode=!on?'details':room?'sim':count?'present':'build';
  switchStation(mode,false,true);
}
$('toBuild').onclick=()=>switchStation('build');
$('toGuide').onclick=()=>switchStation('guide');
$('toSim').onclick=()=>{
  if(inset) return expandSimulation();
  if(station==='sim') return shrinkSimulation();
  switchStation('sim',true);
};
$('benchExplode').onclick=()=>{
  closeEditor();
  time=time?0:count;
  update();
};
function benchInfo() {
  const p=inset?null:selected, group=p?[p]:parts;
  const size=zero.map((_,k)=>{
    const low=Math.min(...group.map(part=>part.center[k]-part.half[k]));
    const high=Math.max(...group.map(part=>part.center[k]+part.half[k]));
    return Number(((high-low)*1000).toPrecision(5));
  });
  const state=!inset && time?'Exploded':'Assembled';
  $('benchName').textContent=p?p.name:state;
  $('benchSize').textContent=(p?'XYZ':parts.length+(parts.length===1?' part':' parts'))+
    ' · '+size.join(' × ')+' mm';
  const verb=time?'Assemble':'Explode';
  $('benchExplode').lastElementChild.textContent=verb;
  $('benchExplode').setAttribute('aria-label',verb);
  $('benchExplode').title=verb;
}
function openWorkspace() {
  buildPalette();
  if(comparison) buildComparison();
  stations.hidden=false;
  markStation();
  $('enter').hidden=false;
  $('mount').hidden=!payload;
  const fragment=location.hash;
  if(comparison && fragment!=='#build' && !(verification && fragment==='#checks')) switchStation('compare');
  else if(verification && fragment!=='#build') switchStation('checks');
  else if(fragment==='#build' || !count) switchStation('build');
  else if(fragment==='#build-it' && canGuide) switchStation('guide');
  else if(fragment==='#simulate') switchStation('sim',true);
  else if(payload && !['#present','#details'].includes(fragment)) setPresentation(true,true);
  else if(fragment==='#present') setPresentation(true);
}
