function show(n) {
  layer=Math.max(1,Math.min(layers,Math.round(n)||1));
  const z=((layer-1)*step+Math.min(max[2],layer*step))/2;
  el('height').textContent='Z '+fmt(z,5)+' mm';
  el('number').value=el('slider').value=layer;
  el('back').disabled=layer===1;
  el('next').disabled=layer===layers;
  for (const p of parts) {
    p.slice=section(p,z);
    p.row.classList.toggle('off',!p.slice);
    p.info.textContent=p.slice ? (p.slice.note ? 'Lines':'In section') : '';
  }
  draw();
}
function play(state) {
  playing=state;
  clearInterval(timer);
  el('play').setAttribute('aria-label',state?'Pause':'Play');
  el('playIcon').setAttribute('d',state?'M4 3H8V17H4ZM12 3H16V17H12Z':'M5 2L18 10 5 18Z');
  if (state) {
    if (layer===layers) show(1);
    timer=setInterval(()=>{
      show(layer+1);
      if (layer===layers) play(false);
    },1000/Number(el('speed').value));
  }
}
function seek(value) { play(false);show(value); }
el('number').max=el('slider').max=layers;
el('slider').disabled=el('play').disabled=layers===1;
el('slider').oninput=e=>seek(Number(e.target.value));
el('number').onchange=e=>seek(Number(e.target.value));
el('play').onclick=()=>play(!playing);
el('speed').onchange=()=>play(playing);
el('back').onclick=()=>seek(layer-1);
el('next').onclick=()=>seek(layer+1);
canvas.onkeydown=e=>{
  if (e.key==='ArrowLeft') seek(layer-1);
  else if (e.key==='ArrowRight') seek(layer+1);
  else if (e.key===' ' && layers>1) play(!playing);
  else return;
  e.preventDefault();
};
document.addEventListener('visibilitychange',()=>{if(document.hidden) play(false)});

function add(parent,tag,text) {
  const item=document.createElement(tag);
  if (text!==undefined) item.textContent=text;
  parent.append(item);
  return item;
}
function settings(label,value) {
  add(el('settings'),'dt',label);
  add(el('settings'),'dd',value);
}
function toggleText() {
  el('toggle').textContent=parts.every(p=>p.check.checked)?'Hide all':'Show all';
}
function init() {
  unpack();
  el('total').textContent=layers.toLocaleString();
  el('count').textContent='('+parts.length+')';
  el('material').textContent=cfg.material.toUpperCase();
  const resin=cfg.process==='resin';
  el('process').textContent=resin?'MSLA':'FDM';
  size.forEach((n,i)=>{
    const cell=add(el('size'),'div');
    add(cell,'span','XYZ'[i]);
    add(cell,'b',fmt(n));
  });
  settings('Plate',fmt(bed[0])+' × '+fmt(bed[1])+' mm');
  settings('Layer height',fmt(step,5)+' mm');
  if (resin) {
    settings('Exposure',fmt(cfg.exposure)+' s');
    settings('Initial exposure',fmt(cfg.initialExposure)+' s');
  } else {
    settings('Nozzle',fmt(cfg.nozzle)+' mm');
    settings('Infill',fmt(cfg.infill)+'%');
  }
  settings('Supports',cfg.supports==='bed'?'Plate only':cfg.supports[0].toUpperCase()+cfg.supports.slice(1));
  el('advice').textContent=resin
    ? 'Check supports, islands and exposure masks in your resin slicer.'
    : 'Check supports, infill and extrusion paths in your slicer.';
  for (const p of parts) {
    p.row=add(el('parts'),'label');p.row.className='part';
    p.check=add(p.row,'input');p.check.type='checkbox';p.check.checked=true;
    p.check.onchange=()=>{toggleText();draw()};
    add(p.row,'i').style.backgroundColor=p.color;
    add(p.row,'span',p.name).title=p.name;
    p.info=add(p.row,'small');
  }
  el('toggle').onclick=()=>{
    const value=parts.some(p=>!p.check.checked);
    for (const p of parts) p.check.checked=value;
    toggleText();draw();
  };
  mode=Math.max(size[0]/bed[0],size[1]/bed[1])<.35?'model':'bed';
  resize();show(1);
  new ResizeObserver(resize).observe(canvas);
}
