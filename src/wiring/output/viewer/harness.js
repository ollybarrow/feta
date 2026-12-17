'use strict';
const el=id=>document.getElementById(id);
const data=JSON.parse(el('data').textContent);
const {wires,connectors,ties=[],trays=[],sleeves=[]}=data;
const fmt=value=>Number(value.toFixed(2)).toLocaleString('en-US');
const mm=value=>fmt(value)+' mm';
const total=sum=>sum>=1000?fmt(sum/1000)+' m':mm(sum);
const labels={wires,connectors,trays};
const covers=new Map(sleeves.map(s=>[s.name,s]));
const sleeve=w=>covers.get(w.name+'.sleeve');
const outside=w=>w.outside_mm??sleeve(w)?.diameter_mm??w.diameter_mm;
const routeType=w=>w.auto_route?'Automatic':'Manual';
const isTray=item=>item && 'start_mm' in item;
const inner=t=>mm(t.width_mm-2*t.wall_mm)+' × '+mm(t.height_mm-t.wall_mm);
const endpoints=new Map();
const links=new Map();
const nets=new Set();
for(const c of connectors) {
  for(const pin of c.pins) endpoints.set(c.name+'.'+pin.name,c);
}
for(const w of wires) {
  nets.add(w.net);
  for(const id of [w.from,w.to]) {
    if(!links.has(id)) links.set(id,[]);
    links.get(id).push(w);
  }
}
let mode='wires', selected=null, viewTable=false, filter='';
const isWire=item=>item && 'points_mm' in item;
function add(parent,tag,text='',className='') {
  const node=document.createElement(tag);
  node.className=className;
  node.textContent=text;
  parent.append(node);
  return node;
}
function button(parent,text,onClick) {
  const b=add(parent,'button',text);
  b.onclick=onClick;
  return b;
}
function swatch(parent,item) {
  const chip=add(parent,'i','',isWire(item)?'swatch':'swatch block');
  chip.style.backgroundColor=item.color;
  return chip;
}
function match(item) {
  if(!filter) return true;
  if(isTray(item)) return (item.name+' tray').toLowerCase().includes(filter);
  const fields=isWire(item)
    ? [item.name,item.from,item.to,item.net,routeType(item),sleeve(item)?.name]
    : [item.name,item.kind,...item.pins.flatMap(p=>[item.name+'.'+p.name,p.net])];
  return fields.join(' ').toLowerCase().includes(filter);
}
function list() {
  const items=labels[mode].filter(match);
  const root=el('list');
  root.replaceChildren();
  if(!items.length) add(root,'p',filter?'No matching '+mode+'.':'No '+mode+' in this plan.');
  for(const item of items) {
    const b=button(root,'',()=>choose(selected===item?null:item));
    b.className='item';
    b.setAttribute('aria-pressed',item===selected);
    swatch(b,item);
    const text=add(b,'span');
    add(text,'b',item.name,'clip');
    const description=isTray(item)?inner(item):isWire(item)?item.from+' → '+item.to:item.kind;
    add(text,'small',description,'clip');
    if(isWire(item) && (item.auto_route||sleeve(item))) {
      add(text,'small',[item.auto_route?'Auto':'',sleeve(item)?'Sleeved':''].filter(Boolean).join(' · '));
    }
    const end=add(b,'em',isTray(item)?mm(item.length_mm):isWire(item)?item.net:item.pins.length+' pins','clip');
    end.style.maxWidth='38%';
    b.title=[item.name,end.textContent,description].join(' · ');
  }
}
function table() {
  const root=el('cutList');
  root.replaceChildren();
  for(const wire of wires.filter(match)) {
    const row=add(root,'tr');
    row.classList.toggle('active',selected===wire);
    row.onclick=()=>choose(wire);
    const first=add(row,'td');
    swatch(first,wire);
    add(first,'button',wire.name);
    for(const value of [wire.net,wire.from,wire.to,wire.awg??'–',fmt(wire.route_mm),fmt(wire.cut_mm)]) add(row,'td',value);
  }
  if(!root.children.length) add(add(root,'tr'),'td','No wires to show.').colSpan=7;
}
