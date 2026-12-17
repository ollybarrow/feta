function pick(x,y) {
  let best=Infinity,item=null;
  for(let i=hit.length-1;i>=0;--i) {
    const h=hit[i];
    if(h.tw) {
      if(Math.abs(h.x-x)<=h.tw/2 && Math.abs(h.y-y)<=12) return h.item;
      continue;
    }
    if(h.pts) {
      const signs=h.pts.map(([ax,ay],i)=>{
        const [bx,by]=h.pts[(i+1)%4];
        return (x-ax)*(by-ay)-(y-ay)*(bx-ax);
      });
      if(signs.every(s=>s>0) || signs.every(s=>s<0)) return item??h.item;
      continue;
    }
    const a=h.a,b=h.b??a;
    const dx=b[0]-a[0],dy=b[1]-a[1];
    const t=Math.min(1,Math.max(0,((x-a[0])*dx+(y-a[1])*dy)/(dx*dx+dy*dy||1)));
    const dist=Math.hypot(a[0]+dx*t-x,a[1]+dy*t-y);
    if(dist<best && dist<h.size/2+7) {best=dist;item=h.item}
  }
  return item;
}
let drag=null;
function rotate(x,y) {
  yaw+=x; pitch=Math.max(-Math.PI/2,Math.min(Math.PI/2,pitch+y));
  el('view').value='iso'; schedule();
}
canvas.onpointerdown=e=>{
  if(drag) return;
  canvas.setPointerCapture(e.pointerId);
  drag={id:e.pointerId,x:e.clientX,y:e.clientY,pan:panMode||e.shiftKey||e.button===1,moved:false};
};
canvas.onpointermove=e=>{
  if(!drag || drag.id!==e.pointerId) return;
  const dx=e.clientX-drag.x,dy=e.clientY-drag.y;
  if(!drag.moved && Math.hypot(dx,dy)<4) return;
  drag.moved=true;drag.x=e.clientX;drag.y=e.clientY;
  if(drag.pan) {shift[0]+=dx;shift[1]+=dy;schedule()}
  else rotate(-dx*.009,dy*.009);
};
canvas.onpointerup=e=>{
  if(!drag || drag.id!==e.pointerId) return;
  if(!drag.moved) choose(pick(e.offsetX,e.offsetY),true);
  drag=null;
};
canvas.onlostpointercapture=()=>{drag=null};
canvas.addEventListener('wheel',e=>{
  e.preventDefault();
  zoom(Math.exp(-Math.max(-300,Math.min(300,e.deltaY))*.002),e.offsetX,e.offsetY);
},{passive:false});
function setView(key) {
  el('view').value=key;
  [yaw,pitch]=views[key];
  fit();
}
canvas.onkeydown=e=>{
  switch(e.key) {
    case 'ArrowLeft': rotate(-.1,0);break;
    case 'ArrowRight': rotate(.1,0);break;
    case 'ArrowUp': rotate(0,.1);break;
    case 'ArrowDown': rotate(0,-.1);break;
    case '+': case '=': zoom(1.25);break;
    case '-': zoom(.8);break;
    case 'f': fit();break;
    case '0': setView('iso');break;
    default:return;
  }
  e.preventDefault();
};
document.onkeydown=e=>{
  if(e.key==='Escape' && e.target!==el('search')) choose(null);
};
for(const id of ['pan','orbit']) el(id).onclick=()=>{
  panMode=id==='pan';
  el('pan').setAttribute('aria-pressed',panMode);
  el('orbit').setAttribute('aria-pressed',!panMode);
};
el('plus').onclick=()=>zoom(1.25);
el('minus').onclick=()=>zoom(.8);
el('reset').onclick=()=>setView('iso');
el('fit').onclick=fit;
el('view').onchange=e=>setView(e.target.value);
el('table').onclick=toggleTable;
el('search').oninput=e=>{
  filter=e.target.value.toLowerCase().trim();
  list();
  choose(null);
};
for(const id of Object.keys(labels)) el(id).onclick=()=>browse(id);
el('wireCount').textContent=wires.length;
el('connectorCount').textContent=connectors.length;
el('trays').hidden=!trays.length;
el('trayCount').textContent=trays.length;
el('name').textContent=data.name;
el('total').textContent=total(data.total_cut_mm)+' total cut';
el('checks').textContent=data.pass?'Checks passed':'Review checks';
el('checks').classList.toggle('warn',!data.pass);
el('checks').onclick=()=>choose(data);
browse(wires.length?'wires':'connectors');
details();
new ResizeObserver(fit).observe(el('stage'));
fit();
