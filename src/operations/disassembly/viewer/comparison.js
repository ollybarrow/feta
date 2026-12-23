// One identity per name in both colour-ID passes. Two 120-part scenes
// fit in the red byte, including the case with no names in common.
const previousParts=new Map(comparison?.parts.map(p=>[p.name,p]));
const pickables=parts.slice();
const bothRevisions=comparison && parts.concat(comparison.parts);
const differences=comparison && [...comparison.changed,...comparison.added,...comparison.removed];
let comparing=false, compared=null, solo=false, split=50;
function uploadPrevious(gl) {
  for(const p of comparison.parts) {
    const current=lookup.get(p.name);
    const id=current?parts.indexOf(current):pickables.push(p)-1;
    upload(gl,p,id,false);
  }
  // Keep the two inputs fixed across Build station colour previews and edits.
  for(const p of bothRevisions) p.savedRGB=p.rgb;
}
function comparisonKey() {
  return comparing?JSON.stringify([split,solo?compared.name:null]):'';
}
function drawSplit(gl,w,h,draw) {
  const cut=Math.round(w*split/100);
  gl.enable(gl.SCISSOR_TEST);
  gl.scissor(0,0,cut,h);
  if(cut) draw(comparison.parts);
  gl.scissor(cut,0,w-cut,h);
  if(cut<w) draw(parts);
  gl.disable(gl.SCISSOR_TEST);
}

const handle=$('wipeHandle');
function setSplit(value) {
  split=clamp(value,0,100);
  $('wipe').style.setProperty('--cut',split+'%');
  handle.setAttribute('aria-valuenow',Math.round(split));
  handle.setAttribute('aria-valuetext',Math.round(split)+'% before, '+(100-Math.round(split))+'% after');
  $('showBefore').setAttribute('aria-pressed',split===100);
  $('showSplit').setAttribute('aria-pressed',split>0 && split<100);
  $('showAfter').setAttribute('aria-pressed',split===0);
  clearHover();
  draw();
}
handle.onpointerdown=e=>{
  if(!e.isPrimary || e.button!==0) return;
  handle.setPointerCapture(e.pointerId);
  setSpin(false);
  clearHover();
};
handle.onpointermove=e=>{
  if(!handle.hasPointerCapture(e.pointerId)) return;
  const rect=canvas.getBoundingClientRect();
  setSplit(100*(e.clientX-rect.left)/rect.width);
};
handle.onkeydown=e=>{
  const target={ArrowLeft:split-5,ArrowDown:split-5,ArrowRight:split+5,ArrowUp:split+5,Home:0,End:100};
  if(!Object.hasOwn(target,e.key)) return;
  e.preventDefault();
  setSplit(target[e.key]);
};
$('showBefore').onclick=()=>setSplit(100);
$('showSplit').onclick=()=>setSplit(50);
$('showAfter').onclick=()=>setSplit(0);

function changeKind(key) {
  if(!lookup.has(key)) return 'Removed';
  if(!previousParts.has(key)) return 'Added';
  if(comparison.geometry.includes(key)) return comparison.appearance.includes(key)?'Shape & finish':'Geometry';
  if(comparison.appearance.includes(key)) return 'Appearance';
  return comparison.changed.includes(key)?'Changed':'Unchanged';
}
function describeSide(button,p,report) {
  const value=button.lastElementChild;
  const peak=report && report[largest(report)];
  value.textContent=!p?'Absent':peak?deviation(peak.maxErrorMm):p.half.map(v=>Number((v*2000).toPrecision(5))).join(' × ');
  button.classList.toggle('miss',!!report && !report.pass);
  button.classList.toggle('pass',!!report?.pass);
}
function chooseRevision(p) {
  clearHover();
  if(solo && compared!==p) resetCamera();
  compared=p;
  selected=lookup.get(p?.name)||null;
  if(!p) solo=false;
  $('soloPart').disabled=!p;
  $('soloPart').setAttribute('aria-pressed',solo);
  $('compareMenu').selectedIndex=p?pickables.indexOf(p)+1:0;
  $('compareName').textContent=p?p.name:'Whole assembly';
  for(const row of $('compareList').children) {
    const active=p===row.modelPart;
    row.setAttribute('aria-pressed',active);
    if(active) row.scrollIntoView({block:'nearest'});
  }
  const before=$('showBefore'), after=$('showAfter');
  let detail;
  if(p) {
    const check=checks.find(c=>c.name===p.name);
    describeSide(before,previousParts.get(p.name),comparison.beforeVerification?.parts.find(c=>c.name===p.name));
    describeSide(after,selected,check);
    detail=changeKind(p.name)+' · '+(check?'Peak error · Limit '+deviation(check.toleranceMm):'XYZ size in mm');
  } else {
    for(const [button,group,report] of [[before,comparison.parts,comparison.beforeVerification],[after,parts,verification]]) {
      button.lastElementChild.textContent=report?
        (report.partCount-report.failedParts)+' of '+report.partCount+' passed':
        group.length+(group.length===1?' part':' parts');
      button.classList.toggle('pass',!!report?.pass);
      button.classList.toggle('miss',!!report && !report.pass);
    }
    detail=differences.length+(differences.length===1?' change':' changes')+' · '+$('compareSummary').textContent;
  }
  $('compareDetail').textContent=detail;
  update();
}
function stepRevision(dir) {
  const index=differences.indexOf(compared?.name);
  const n=differences.length;
  const key=differences[((index<0?(dir>0?-1:0):index)+dir+n)%n];
  chooseRevision(lookup.get(key)||previousParts.get(key));
}
$('prevRevision').onclick=()=>stepRevision(-1);
$('nextRevision').onclick=()=>stepRevision(1);
$('compareMenu').onchange=e=>chooseRevision(pickables[e.target.selectedIndex-1]||null);
$('soloPart').onclick=()=>{
  solo=!solo;
  resetCamera();
  chooseRevision(compared);
};
$('toCompare').onclick=()=>switchStation('compare');
function buildComparison() {
  $('compareCount').textContent=differences.length;
  $('compareSummary').textContent=comparison.unchanged+' unchanged'+(comparison.reordered?' · Order changed':'');
  $('prevRevision').hidden=$('nextRevision').hidden=!differences.length;
  $('showBefore').title=comparison.name;
  $('showAfter').title=name;
  $('compareMenu').add(new Option('Whole assembly'));
  for(const p of pickables) $('compareMenu').add(new Option(changeKind(p.name)+' · '+p.name));
  for(const key of differences) {
    const p=lookup.get(key)||previousParts.get(key);
    const row=document.createElement('button');
    row.innerHTML='<span><b></b><small></small></span>';
    row.querySelector('b').textContent=key;
    row.querySelector('small').textContent=changeKind(key);
    row.modelPart=p;
    row.title=key;
    row.prepend(makeTile(p));
    row.onclick=()=>chooseRevision(p);
    $('compareList').append(row);
  }
  setSplit(50);
  chooseRevision(null);
}
