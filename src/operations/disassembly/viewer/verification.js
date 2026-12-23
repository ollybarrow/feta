// Reports are recomputed at export time. Switching representations moves the
// measurement overlay only. The editable mesh is always the native one.
const checks=verification?.parts||[];
const checkedPart=p=>p && checks.some(c=>c.name===p.name);
let checking=false, isolated=false, checkIndex=Math.max(0,checks.findIndex(c=>!c.pass));
let surfaceKey='native';
function deviation(value) {
  return Number(value.toPrecision(4))+' mm';
}
function largest(c) {
  if(c.native.pass!==c.packed.pass) return c.native.pass?'packed':'native';
  return c.packed.maxErrorMm>c.native.maxErrorMm?'packed':'native';
}
function buildChecks() {
  const {partCount,pointCount,failedParts}=verification;
  const passed=partCount-failedParts;
  $('checkSummary').textContent=passed+' of '+partCount+' passed';
  $('checkStatus').textContent=failedParts?failedParts+' out of tolerance':'Within tolerance';
  $('checkStatus').classList.toggle('miss',failedParts>0);
  $('checkTotal').textContent=partCount+(partCount===1?' part':' parts')+' · '+pointCount.toLocaleString()+' points';
  $('prevCheck').hidden=$('nextCheck').hidden=partCount===1;
  checks.forEach((c,i)=>{
    const row=document.createElement('button');
    row.innerHTML='<span><b></b><small></small></span><i></i>';
    row.querySelector('b').textContent=c.name;
    row.querySelector('small').textContent=deviation(c[largest(c)].maxErrorMm);
    row.lastChild.textContent=c.pass?'✓':'!';
    row.classList.toggle('miss',!c.pass);
    row.title=c.name+' · '+(c.pass?'Passed':'Out of tolerance');
    row.setAttribute('aria-label',row.title);
    row.prepend(makeTile(lookup.get(c.name)));
    row.onclick=()=>showCheck(i);
    $('checkList').append(row);
    $('checkMenu').add(new Option(row.title,i));
  });
}
function showCheck(index) {
  clearHover();
  const previous=checkIndex;
  checkIndex=(index+checks.length)%checks.length;
  const c=checks[checkIndex];
  if(previous!==checkIndex && isolated) resetCamera();
  selected=lookup.get(c.name);
  const rows=$('checkList').children;
  for(const row of rows) row.setAttribute('aria-pressed',row===rows[checkIndex]);
  rows[checkIndex].scrollIntoView({block:'nearest'});
  $('checkName').textContent=c.name;
  $('checkMenu').selectedIndex=checkIndex;
  $('checkLimit').textContent=deviation(c.toleranceMm);
  locatePeak(largest(c));
  update();
}
function locatePeak(key) {
  surfaceKey=key;
  const c=checks[checkIndex], report=c[key];
  for(const kind of ['native','packed']) {
    const button=$(kind+'Peak');
    button.setAttribute('aria-pressed',key===kind);
    button.classList.toggle('miss',!c[kind].pass);
    button.lastChild.textContent=deviation(c[kind].maxErrorMm);
  }
  $('checkDetail').textContent=(key==='native'?'Native':'Packed')+' · '+report.outsideTolerance+
    ' of '+c.pointCount+' outside · RMS '+deviation(report.rmsErrorMm);
  draw();
}
$('toChecks').onclick=()=>switchStation('checks');
$('prevCheck').onclick=()=>showCheck(checkIndex-1);
$('nextCheck').onclick=()=>showCheck(checkIndex+1);
$('checkMenu').onchange=e=>showCheck(e.target.selectedIndex);
$('nativePeak').onclick=()=>locatePeak('native');
$('packedPeak').onclick=()=>locatePeak('packed');
$('isolateCheck').onclick=()=>{
  isolated=!isolated;
  $('isolateCheck').setAttribute('aria-pressed',isolated);
  resetCamera();
};
if(verification) buildChecks();

// The leader is a projected annotation, visible even behind another part.
// The diamond and dot are drawn at true scale and may coincide on screen.
function drawCheck(project,w,h) {
  const report=checks[checkIndex][surfaceKey], peak=report.worst;
  const [x,y]=project(peak.closestMm.map(v=>v/1000));
  if(x<0 || x>w || y<0 || y>h) return;
  const [rx,ry]=project(peak.referenceMm.map(v=>v/1000));
  const colour=report.pass?'#06765c':'#bc421c';
  const label=(surfaceKey==='native'?'Native':'Packed')+'  '+deviation(report.maxErrorMm);
  ctx.save();
  ctx.font='600 12px Arial, sans-serif';
  const width=ctx.measureText(label).width+26;
  const dir=x>w/2?-1:1;
  const left=clamp(x+dir*54-(dir<0?width:0),6,w-width-6);
  const below=y<100 || (y>h*.55 && y+94<h);
  const top=clamp(y+(below?54:-84),6,h-36);
  ctx.lineWidth=1.6;
  ctx.shadowColor='#162b4440';
  ctx.shadowBlur=5;
  ctx.strokeStyle=ctx.fillStyle=colour;
  ctx.beginPath();
  ctx.moveTo(x,y);
  ctx.lineTo(x+dir*44,top+15);
  ctx.lineTo(left+width/2,top+15);
  ctx.stroke();
  ctx.beginPath();
  ctx.roundRect(left,top,width,30,9);
  ctx.fill();
  ctx.fillStyle='white';
  ctx.fillText(label,left+13,top+19);
  ctx.shadowBlur=0;
  if(Math.hypot(rx-x,ry-y)>9) {
    ctx.beginPath();
    ctx.moveTo(x,y);
    ctx.lineTo(rx,ry);
    ctx.setLineDash([3,3]);
    ctx.stroke();
    ctx.setLineDash([]);
    ctx.beginPath();
    ctx.moveTo(rx-5,ry);
    ctx.lineTo(rx,ry-5);
    ctx.lineTo(rx+5,ry);
    ctx.lineTo(rx,ry+5);
    ctx.closePath();
    ctx.fill();
    ctx.stroke();
  }
  ctx.beginPath();
  ctx.arc(x,y,5,0,Math.PI*2);
  ctx.fillStyle=colour;
  ctx.strokeStyle='white';
  ctx.lineWidth=2;
  ctx.fill();
  ctx.stroke();
  ctx.restore();
}

// Carry the chosen witness into Build station. An explicit new pick wins.
function pinMeasurement(part) {
  const c=checks[checkIndex], report=c[surfaceKey];
  part.pin=report.worst.closestMm.map(x=>x/1000);
  part.measurement={surface:surfaceKey,toleranceMm:c.toleranceMm,
    errorMm:report.maxErrorMm,...report.worst};
}
