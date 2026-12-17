'use strict';
const el=id=>document.getElementById(id);
const {plan,report}=JSON.parse(el('data').textContent);
const {components,traces,holes,size_mm:[W,H]}=plan;
const board=el('board'),sheet=el('sheet');
const sizeText=W+' × '+H+' mm';
const fmt=n=>Number(n.toFixed(3)).toLocaleString('en-US');
const mm=n=>fmt(n)+' mm';
const isPart=o=>o && Object.hasOwn(o,'reference');
const color=(s,fallback)=>/^#[\da-f]{6}$/i.test(s)?s:fallback;
const coords=at=>at.map(fmt).join(', ')+' mm';
const byRef=new Map(components.map(c=>[c.reference,c]));
const byNet=new Map();
function netData(name){
  if(!byNet.has(name)) byNet.set(name,{name,pins:[],traces:[],length:0,connected:null});
  return byNet.get(name);
}
for(const c of components) for(const p of c.pads) {
  if(p.net) netData(p.net).pins.push({part:c,pad:p,label:c.reference+'.'+p.pin});
}
for(const t of traces) if(t.net){
  const net=netData(t.net);
  net.traces.push(t);
  t.points_mm.forEach(([x,y],i,a)=>{if(i) net.length+=Math.hypot(x-a[i-1][0],y-a[i-1][1])});
}
for(const n of report.nets||[]) if(n.name) netData(n.name).connected=n.connected;
const nets=[...byNet.values()];
const layers={front:true,back:true,parts:true,silk:true};
let active=null,tab=components.length?'components':'nets',review=false;
function add(parent,tag,text,cls){
  const e=document.createElement(tag);
  if(text!=null) e.textContent=text;
  if(cls) e.className=cls;
  parent.append(e);
  return e;
}
function press(button,value){button.setAttribute('aria-pressed',value)}
function swatch(parent,c){
  const e=add(parent,'i',null,'swatch'+(isPart(c)?' block':''));
  e.style.background=isPart(c)?color(c.color,'#627682'):c.connected===false?'#c65d24':'#187960';
}
function filter(){
  press(el('components'),tab==='components');
  press(el('nets'),tab==='nets');
  const root=el('list');
  root.replaceChildren();
  const q=el('search').value.toLowerCase().trim();
  for(const item of tab==='components'?components:nets){
    const part=isPart(item);
    if(q){
      const terms=part?[item.reference,item.value,item.footprint,...item.pads.flatMap(p=>[p.net,item.reference+'.'+p.pin])]:[item.name,...item.pins.map(p=>p.label)];
      if(!terms.some(t=>String(t).toLowerCase().includes(q))) continue;
    }
    const b=add(root,'button',null,'item');
    swatch(b,item);
    const label=add(b,'span');
    add(label,'b',part?item.reference:item.name,'clip');
    add(label,'em',part?item.value:item.pins.map(p=>p.label).join(' · ')||'No pads','clip');
    if(part) add(b,'small',item.pads.length+' pads');
    else if(item.connected===false) add(b,'span','Open','status');
    else add(b,'small',mm(item.length));
    press(b,active===item);
    b.onclick=()=>select(item);
  }
  if(!root.childElementCount) add(root,'p',q?'No matching entries.':'Nothing on this board.');
}
function details(){
  const root=el('details');
  root.replaceChildren();
  const row=add(root,'div',null,'row');
  const title=add(row,'h2');
  const stats=add(root,'div',null,'stats');
  function metric(key,value){
    const box=add(stats,'div');
    add(box,'span',key);
    add(box,'strong',value);
  }
  if(review){
    title.textContent='Board checks';
    const list=add(root,'ul');
    for(const w of report.warnings) add(list,'li',w);
    add(row,'button','Close').onclick=()=>select(null);
    if(!report.warnings.length) add(root,'p','No board warnings. Verify the design and manufacturing rules independently.');
  }else if(active){
    swatch(title,active);
    add(title,'span',isPart(active)?active.reference+' · '+active.value:active.name);
    add(row,'button','Clear').onclick=()=>select(null);
    const pins=add(root,'div',null,'pinout');
    if(isPart(active)){
      metric('Footprint',active.footprint);
      metric('Centre',coords(active.at_mm));
      metric('Rotation',fmt(active.rotation_deg)+'°');
      metric('Body',active.body_mm.map(fmt).join(' × ')+' mm');
      for(const p of active.pads){
        const button=add(pins,'button',p.pin);
        add(button,'span',p.net||'Unassigned');
        button.disabled=!p.net;
        button.onclick=()=>select(byNet.get(p.net));
      }
    }else{
      metric('Pads',active.pins.length);
      metric('Track length',mm(active.length));
      metric('Copper layers',[...new Set(active.traces.map(t=>t.layer))].join(', ')||'No tracks');
      if(typeof active.connected==='boolean') metric('Routing',active.connected?'Connected':'Open');
      for(const pin of active.pins) add(pins,'button',pin.label).onclick=()=>select(pin.part);
    }
  }else{
    title.textContent=plan.name;
    metric('Board',sizeText);
    metric('Thickness',mm(plan.thickness_mm));
    metric('Pads',components.reduce((s,c)=>s+c.pads.length,0));
    metric('Tracks',traces.length);
    metric('Holes',holes.length);
    add(root,'p','Select a pad or track to follow a net. Drag to pan. Scroll to zoom. Both layers are viewed from the front.');
  }
  root.scrollTop=0;
}
