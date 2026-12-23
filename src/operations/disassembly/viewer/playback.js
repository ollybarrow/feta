'use strict';
const $ = id => document.getElementById(id);
const {name,parts,steps,anchor,pass,blocked,source,mount,verification,comparison} = JSON.parse($('model').textContent);
const canvas = $('viewport'), overlay = $('guides'), ctx = overlay.getContext('2d');
const count = steps.length, lookup = new Map(parts.map(p=>[p.name,p]));
const blockedNames = new Set(blocked.map(s=>s.part)), zero = [0,0,0];
const pad = i => String(i).padStart(2,'0');
const clamp = (x,min,max) => Math.min(Math.max(x,min),max);
const mm = x => Number((x*1000).toPrecision(4))+' mm';
let time=count, playing=0, selected=null, paths=true, yaw=.68, pitch=.43, zoom=1;
let renderer, dirty=false, last=0, panX=0, panY=0;

document.title = name+' · Feta';
document.body.classList.toggle('static',!count);
$('name').textContent = name;
$('result').textContent = pass ? 'Complete path' : 'Partial path';
$('result').classList.toggle('partial',!pass);
$('count').textContent = parts.length + (parts.length===1?' part':' parts');
$('scrub').max=count;
if(!count) {
  $('result').textContent='Static model';
  $('result').classList.remove('partial');
  document.querySelector('header .label').textContent='Inspection';
  document.querySelector('aside h2').textContent='Parts';
  $('fallback').textContent='Enable WebGL to see the model. The part list remains available.';
} else if(!pass) {
  $('warning').hidden=false;
  $('warning').textContent = blocked.length+' blocked. Only planned moves are shown. Blocked parts stay in place.';
}
for(const id of ['play','reverse','scrub','exploded']) $(id).disabled = !count;
steps.forEach((s,i)=>{
  const p=lookup.get(s.part);
  p.order=i;
  p.move=s.offset;
});
const ordered=parts.slice().sort((a,b)=>(a.order??count)-(b.order??count));
for(const p of ordered) {
  const step=steps[p.order], blocked=blockedNames.has(p.name);
  const row=document.createElement('button');
  row.className=blocked?'step blocked':'step';
  row.innerHTML='<span class="num"></span><span class="swatch"></span><span class="name"></span><span class="vector"></span>';
  const [num,swatch,label,vector]=row.children;
  swatch.style.backgroundColor=p.color;
  label.textContent=p.name;
  if(step) {
    num.textContent=pad(p.order+1);
    const detail=document.createElement('small');
    detail.textContent=(step.fastener?'Fastener · ':'')+mm(Math.hypot(...p.move));
    label.append(detail);
    vector.textContent=step.direction.toUpperCase();
  } else {
    num.textContent=blocked?'!':'–';
    vector.textContent=blocked?'Blocked':p.name===anchor?'Anchor':'Fixed';
  }
  p.row=row;
  row.onclick=()=>select(p);
  $('list').append(row);
}
function select(p) {
  playing=0;
  selected=selected===p?null:p;
  update();
}
function jump(t) {
  time=clamp(t,0,count);
  playing=0;
  selected=null;
  update();
}
function play(sign) {
  if(playing===sign) playing=0;
  else {
    playing=sign;
    if(sign>0 && time===count) time=0;
    if(sign<0 && time===0) time=count;
    selected=null;
    last=performance.now();
  }
  update();
}
$('assembled').onclick=()=>jump(0);
$('exploded').onclick=()=>jump(count);
$('previous').onclick=()=>jump(Math.ceil(time)-1);
$('next').onclick=()=>jump(Math.floor(time)+1);
$('play').onclick=()=>play(playing||1);
$('reverse').onclick=()=>play(-1);
$('scrub').oninput=e=>jump(+e.target.value);
let focusPart;
function update() {
  const index=clamp(playing<0?Math.floor(time):Math.ceil(time)-1,0,count-1);
  const current=steps[index];
  const active=playing || (time>0 && time<count);
  const part=selected || (active && current ? lookup.get(current.part):null);
  if(focusPart!==part) {
    focusPart=part;
    for(const p of parts) p.row.setAttribute('aria-pressed',p===part);
    if(part && !selected && playing) {
      const list=$('list'), r=part.row.getBoundingClientRect(), l=list.getBoundingClientRect();
      if(r.bottom>l.bottom || r.top<l.top) list.scrollTop+=r.top-l.top;
    }
  }
  $('phase').textContent = selected ? 'Selected' : active ? 'Step '+pad(index+1) : time===0?'Assembled':'Exploded';
  $('focus').textContent = part?.name || '';
  $('distance').textContent=part?.move?mm(Math.hypot(...part.move))+' · '+steps[part.order].direction.toUpperCase():'Orthographic · Y up';
  $('counter').textContent=pad(Math.ceil(time))+' / '+pad(count);
  $('scrub').value=time;
  $('scrub').setAttribute('aria-valuetext','Step '+Math.ceil(time)+' of '+count);
  $('assembled').setAttribute('aria-pressed',time===0);
  $('exploded').setAttribute('aria-pressed',count>0 && time===count);
  $('previous').disabled=time===0;
  $('next').disabled=time===count;
  $('play').title=playing?'Pause':'Play';
  $('play').setAttribute('aria-label',$('play').title);
  $('glyph').setAttribute('d',playing?'M7 5h3v14H7zM14 5h3v14h-3z':'M7 4l12 8-12 8Z');
  if(station==='build') {
    benchInfo();
    selectEntry();
  }
  draw();
}
function draw() {
  if(!dirty) requestAnimationFrame(frame);
  dirty=true;
}
function frame(now) {
  dirty=false;
  if(presenting) advanceView(now);
  else if(playing) {
    time=clamp(time+playing*clamp(now-last,0,100)/500,0,count);
    last=now;
    if((time===0 && playing<0)||(time===count && playing>0)) playing=0;
    update();
  }
  if(renderer) renderer(false);
}
