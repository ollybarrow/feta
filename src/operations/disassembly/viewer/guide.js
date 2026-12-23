// Slider time counts removals. Fitting step i goes from count-i to count-i-1.
// Keep the seated step in focus until the user chooses another one.
let guideIndex=0, guideTime=count;
const guideSteps=$('guideSteps');
function guideVisible(p) {
  if(comparing) return !solo || p.name===compared.name;
  if(checking && isolated) return p===selected;
  return station!=='guide' || p.order===undefined || p.order>=count-guideIndex-1;
}
function enterGuide() {
  if(!count || !pass || blocked.length) return;
  if(!guideSteps.length) {
    for(let i=0;i<count;i++) {
      const option=document.createElement('option');
      option.value=String(i);
      option.textContent=(i+1)+'. '+steps[count-i-1].part;
      guideSteps.add(option);
    }
  }
  playing=0;
  time=guideTime;
  syncGuide();
}
function leaveGuide() {
  guideTime=time;
  playing=0;
}
function setGuideFill() {
  $('guideFill').style.width=(100*(count-time)/count)+'%';
}
function syncGuide() {
  const step=steps[count-guideIndex-1];
  selected=lookup.get(step.part);
  const ready=time===count-guideIndex, fitted=time===count-guideIndex-1;
  const complete=time===0;
  const verb=playing?'Pause':fitted?'Replay':ready?'Fit part':'Resume';
  const axis=(step.direction[0]==='+'?'−':'+')+step.direction[1].toUpperCase();
  const travel=Number(step.distanceMm.toPrecision(5))+' mm';
  const warning=step.fastener?' Check fastener specs.':'';
  const hint=fitted?(complete?'All parts fitted.':'Fitted. Choose the next step.')
    :'Move '+travel+' along '+axis+' from the exploded view. Keep '+anchor+' fixed.';
  guideSteps.selectedIndex=guideIndex;
  guideSteps.disabled=count===1;
  $('guidePrev').hidden=$('guideNext').hidden=count===1;
  $('guideProgress').textContent=complete?'Complete':'Step '+(guideIndex+1)+' of '+count;
  $('guideTitle').textContent=complete?'Assembled':step.part;
  $('guideHint').textContent=hint+warning;
  $('guidePrev').disabled=guideIndex===0;
  $('guideNext').disabled=guideIndex===count-1;
  $('guideVerb').textContent=verb;
  $('guidePlay').setAttribute('aria-label',verb+' · '+step.part);
  playIcon('guidePlay',verb);
  thumbnail(selected,$('guideTile'));
  setGuideFill();
  update();
}
function chooseGuideStep(index) {
  if(station!=='guide' || !count) return;
  guideIndex=clamp(index,0,count-1);
  time=count-guideIndex;
  playing=0;
  syncGuide();
}
guideSteps.onchange=()=>chooseGuideStep(guideSteps.selectedIndex);
$('guidePrev').onclick=()=>chooseGuideStep(guideIndex-1);
$('guideNext').onclick=()=>chooseGuideStep(guideIndex+1);
$('guideReset').onclick=()=>chooseGuideStep(0);
$('guidePlay').onclick=()=>{
  if(station!=='guide' || !count) return;
  if(playing) playing=0;
  else {
    if(rotating) setSpin(false);
    if(time===count-guideIndex-1) time=count-guideIndex;
    playing=-1;
    last=performance.now();
  }
  syncGuide();
};
function advanceGuide(now) {
  if(!playing) return;
  const target=count-guideIndex-1;
  time-=Math.max(0,now-last)/1300;
  last=Math.max(last,now);
  if(reduced.matches || time<=target) {
    time=target;
    playing=0;
    syncGuide();
  } else {
    setGuideFill();
    draw();
  }
}

// The overlay uses CSS pixels, with the same projection as the part mesh.
function drawGuide(project) {
  if(!selected || time===selected.order) return;
  const [x,y]=project(selected.moved), [tx,ty]=project(selected.center);
  const length=Math.hypot(tx-x,ty-y);
  if(length<4) return;
  ctx.save();
  ctx.translate(tx,ty);
  ctx.rotate(Math.atan2(ty-y,tx-x));
  ctx.lineCap='round';
  ctx.lineJoin='round';
  for(const halo of [true,false]) {
    ctx.strokeStyle=ctx.fillStyle=halo?'#fff':'#0985ff';
    ctx.lineWidth=halo?5:2;
    if(length>20) {
      ctx.setLineDash([5,6]);
      ctx.beginPath();
      ctx.moveTo(-length,0);
      ctx.lineTo(-12,0);
      ctx.stroke();
      ctx.setLineDash([]);
      ctx.beginPath();
      ctx.moveTo(-15,-5);
      ctx.lineTo(-8,0);
      ctx.lineTo(-15,5);
      ctx.stroke();
    }
    ctx.beginPath();
    ctx.arc(0,0,halo?5:3,0,Math.PI*2);
    ctx.fill();
  }
  ctx.restore();
}
