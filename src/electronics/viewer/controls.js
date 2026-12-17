function targetItem(target){
  const tag=target.closest('[data-net],[data-ref]')?.dataset;
  return tag?.net?byNet.get(tag.net):byRef.get(tag?.ref);
}
function select(item,showChecks=false){
  active=item;
  review=showChecks;
  if(active){
    const group=isPart(active)?'components':'nets';
    if(tab!==group) el('search').value='';
    tab=group;
  }
  filter();
  details();
  draw();
  for(const node of sheet.querySelectorAll('[data-ref],[data-net]'))
    node.classList.toggle('active',!!active&&targetItem(node)===active);
}
let cx=W/2,cy=H/2,zoom=1;
function scale(){
  return zoom*Math.min(Math.max(1,board.clientWidth-55)/W,Math.max(1,board.clientHeight-48)/H);
}
function view(){
  if(!board.clientWidth||!board.clientHeight) return;
  const w=board.clientWidth/scale(),h=board.clientHeight/scale();
  board.setAttribute('viewBox',[cx-w/2,cy-h/2,w,h].join(' '));
  el('zoom').textContent=Math.round(100*zoom)+'%';
}
function fit(){cx=W/2;cy=H/2;zoom=1;view()}
function magnify(factor,dx=0,dy=0){
  const before=1/scale();
  zoom=Math.min(100,Math.max(.4,zoom*factor));
  cx+=dx*(before-1/scale());
  cy+=dy*(before-1/scale());
  view();
}
function showSheet(open){
  press(el('layout'),!open);
  press(el('schematic'),open);
  board.toggleAttribute('hidden',open);
  for(const id of ['controls','layers','xy']) el(id).hidden=open;
  for(const id of ['print','sheetNote','sheet']) el(id).hidden=!open;
  view();
}
el('layout').onclick=()=>showSheet(false);
el('schematic').onclick=()=>showSheet(true);
el('print').onclick=()=>window.print();
el('fit').onclick=fit;
el('minus').onclick=()=>magnify(.8);
el('plus').onclick=()=>magnify(1.25);
el('clear').onclick=()=>{el('search').value='';select(null);fit()};
el('search').oninput=filter;
el('checks').onclick=()=>select(null,!review);
for(const id of ['components','nets']) el(id).onclick=()=>{tab=id;filter()};
for(const id of Object.keys(layers)) el(id).onclick=()=>{
  layers[id]=!layers[id];
  press(el(id),layers[id]);
  draw();
};
sheet.onclick=e=>select(targetItem(e.target));
window.addEventListener('keydown',e=>{if(e.key==='Escape') select(null)});
board.onkeydown=e=>{
  const step=42/scale();
  switch(e.key){
    case '+':case '=':magnify(1.25);break;
    case '-':magnify(.8);break;
    case 'Home':case 'f':fit();break;
    case 'ArrowLeft':cx-=step;break;
    case 'ArrowRight':cx+=step;break;
    case 'ArrowUp':cy-=step;break;
    case 'ArrowDown':cy+=step;break;
    default:return;
  }
  view();
  e.preventDefault();
};
function offset(e){
  const rect=board.getBoundingClientRect();
  return [e.clientX-rect.left-rect.width/2,e.clientY-rect.top-rect.height/2];
}
board.addEventListener('wheel',e=>{
  e.preventDefault();
  magnify(Math.exp(-e.deltaY*.0018),...offset(e));
},{passive:false});
let drag=null;
board.onpointerdown=e=>{
  if(e.button!==0||drag) return;
  drag={id:e.pointerId,x:e.clientX,y:e.clientY,cx,cy,item:targetItem(e.target)};
  board.setPointerCapture(e.pointerId);
};
board.onpointermove=e=>{
  if(drag?.id===e.pointerId){
    const dx=e.clientX-drag.x,dy=e.clientY-drag.y;
    if(Math.hypot(dx,dy)>4) drag.moved=true;
    if(drag.moved){
      board.classList.add('drag');
      cx=drag.cx-dx/scale();
      cy=drag.cy-dy/scale();
      view();
    }
  }
  const [dx,dy]=offset(e);
  el('xy').textContent=coords([cx+dx/scale(),cy+dy/scale()]);
};
board.onpointerleave=()=>{el('xy').textContent=''};
board.onpointerup=e=>{if(drag?.id===e.pointerId&&!drag.moved) select(drag.item)};
board.onlostpointercapture=e=>{
  if(drag?.id===e.pointerId){drag=null;board.classList.remove('drag')}
};
new ResizeObserver(view).observe(board);
el('checks').classList.toggle('warn',!report.pass||report.warnings.length>0);
el('checks').textContent=report.warnings.length?report.warnings.length+' warning'+(report.warnings.length===1?'':'s'):report.pass?'Checks passed':'Review checks';
el('partCount').textContent=components.length;
el('netCount').textContent=nets.length;
el('dims').textContent=sizeText;
el('name').textContent=plan.name;
document.title=plan.name+' · Feta PCB';
select(null);
fit();
