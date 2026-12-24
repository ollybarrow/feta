// Project one millimetre in each world direction. Only the handle captures
// the drag, so orbit, zoom and pan elsewhere keep their usual bindings.
const handleColors=['#d33349','#00836c','#2955ec'];
let axisDrag=null;
const handles=['X','Y','Z'].map((letter,i)=>{
  const node=document.createElement('button');
  node.className='moveHandle';
  node.id='handle'+letter;
  node.textContent=letter;
  node.style.setProperty('--axis',handleColors[i]);
  node.title='Drag along '+letter+' or enter an offset';
  node.setAttribute('aria-label',node.title);
  node.hidden=true;
  $('stage').append(node);
  node.onpointerdown=e=>{
    if(axisDrag || fingers.size || e.button!==0 || !placement) return;
    setSpin(false);
    node.setPointerCapture(e.pointerId);
    axisDrag={id:e.pointerId,i,x:e.clientX,y:e.clientY,start:placement.target[i],step:node.step};
  };
  node.onpointermove=e=>{
    const drag=axisDrag;
    if(e.pointerId!==drag?.id || !placement) return;
    const delta=[e.clientX-drag.x,e.clientY-drag.y];
    if(!drag.moved && Math.hypot(...delta)<3) return;
    drag.moved=true;
    const [u,v]=drag.step;
    const mm=(delta[0]*u+delta[1]*v)/(u*u+v*v);
    const snap=e.shiftKey?1:10;
    setOffsets(placement.target.map((value,k)=>i===k?Math.round((drag.start+mm)*snap)/snap:value));
  };
  node.onpointerup=e=>{
    if(axisDrag?.id!==e.pointerId) return;
    if(!axisDrag.moved) placeInputs[i].focus({preventScroll:true});
    axisDrag=null;
  };
  node.onlostpointercapture=node.onpointercancel=e=>{
    if(axisDrag?.id!==e.pointerId) return;
    if(placement) setOffsets(placement.target.map((v,k)=>i===k?axisDrag.start:v));
    axisDrag=null;
  };
  node.onclick=e=>{if(!e.detail) placeInputs[i].focus({preventScroll:true})};
  return node;
});
function hideHandles() {
  axisDrag=null;
  for(const node of handles) node.hidden=true;
}

function drawPlacement(project,w,h) {
  if(placement.gap.open) return drawGap(project,w,h);
  const a=project(marks[0].pointM);
  const base=marks[1].pointM;
  const point=base.map((v,k)=>v+placement.shift[k]);
  const b=project(point);
  const vectors=handles.map((_,i)=>sub(project(point.map((v,k)=>i===k?v+.001:v)),b));
  const longest=Math.max(...vectors.map(v=>Math.hypot(...v)));
  ctx.save();
  ctx.lineCap='round';
  function line(start,end,color,dashed=false) {
    ctx.beginPath();
    ctx.moveTo(...start);
    ctx.lineTo(...end);
    ctx.strokeStyle='white';
    ctx.lineWidth=4;
    ctx.stroke();
    if(dashed) ctx.setLineDash([4,4]);
    ctx.strokeStyle=color;
    ctx.lineWidth=2;
    ctx.stroke();
    ctx.setLineDash([]);
  }
  function mark(at,label,color,r) {
    ctx.beginPath();
    ctx.arc(...at,r,0,Math.PI*2);
    ctx.fillStyle=color;
    ctx.fill();
    ctx.strokeStyle='white';
    ctx.lineWidth=2;
    ctx.stroke();
    if(label) {
      ctx.font='bold 11px sans-serif';
      ctx.textAlign='center';
      ctx.textBaseline='middle';
      ctx.fillStyle='white';
      ctx.fillText(label,at[0],at[1]+.5);
    }
  }
  if(placement.ready && Math.hypot(...sub(project(base),b))>14) {
    line(project(base),b,'#66748d',true);
    mark(project(base),'','#66748d',4);
  }
  line(a,b,'#2350de');
  const ends=[];
  handles.forEach((node,i)=>{
    const vector=vectors[i], len=Math.hypot(...vector);
    if(placement.before || !placement.target.every(Number.isFinite) || len<longest*.16 || !len) {
      node.hidden=true;
      return;
    }
    const dest=length=>b.map((x,k)=>x+vector[k]*length/len);
    const visible=p=>p[0]>20 && p[0]<w-20 && p[1]>20 && p[1]<h-20;
    const end=[65,-65,110,-110].map(dest).find(p=>visible(p) &&
      [a,...ends].every(q=>Math.hypot(...sub(p,q))>41));
    if(!end) {
      node.hidden=axisDrag?.i!==i;
      return;
    }
    node.step=vector;
    node.style.left=end[0]+'px';
    node.style.top=end[1]+'px';
    node.hidden=false;
    ends.push(end);
    line(b,end,handleColors[i]);
  });
  if(Math.hypot(...sub(a,b))>22) mark(a,'A','#244fe4',10);
  mark(b,'B','#16223b',11);
  ctx.restore();
}
