// All camera coordinates use bed mm. Zoom and pan redraw cached contours.
let width, height, scale, center, mode, drag;
const sx = x => (x-center[0])*scale+width/2;
const sy = y => height/2+14-(y-center[1])*scale;
function fit(kind) {
  if (orbiting) return renderer.fit(kind);
  mode=kind;
  const model=kind==='model';
  center=model ? [(min[0]+max[0])/2,(min[1]+max[1])/2] : [bed[0]/2,bed[1]/2];
  const [w,h]=model ? size : bed;
  scale=Math.min((width-88)/Math.max(w,.01),(height-110)/Math.max(h,.01));
  if (model) scale*=.83;
  draw();
}
function draw() {
  if (orbiting) return renderer.draw();
  const ratio=canvas.width/width;
  ctx.setTransform(ratio,0,0,ratio,0,0);
  ctx.clearRect(0,0,width,height);
  el('bed').setAttribute('aria-pressed',mode==='bed');
  el('model').setAttribute('aria-pressed',mode==='model');
  const x0=sx(0),y0=sy(bed[1]),x1=sx(bed[0]),y1=sy(0);
  ctx.fillStyle='#fdfefe';
  ctx.fillRect(x0,y0,x1-x0,y1-y0);
  ctx.lineWidth=1;
  ctx.strokeStyle='#879ca6';
  ctx.strokeRect(x0,y0,x1-x0,y1-y0);

  // Adaptive grid. Restrict the loops to visible coordinates at high zoom.
  const target=64/scale;
  const power=Math.pow(10,Math.floor(Math.log10(target)));
  const major=[1,2,5,10].find(x=>x*power>=target)*power;
  const grid=major/5;
  const left=Math.max(0,center[0]-width/2/scale),bottom=Math.max(0,center[1]-(height/2-14)/scale);
  const right=Math.min(bed[0],left+width/scale),top=Math.min(bed[1],bottom+height/scale);
  ctx.font='11px ui-monospace,monospace';
  ctx.fillStyle='#526772';
  ctx.lineWidth=1;
  for (let axis=0;axis<2;axis++) {
    const vertical=axis===0;
    ctx.textAlign=vertical?'center':'right';
    const start=vertical?left:bottom, end=vertical?right:top;
    for (let i=Math.ceil(start/grid);i*grid<=end;i++) {
      const value=i*grid,x=sx(value),y=sy(value);
      if (i && value<bed[axis]) {
        ctx.beginPath();
        ctx.strokeStyle=i%5?'#ecf0f2':'#d7e0e4';
        if (vertical) {ctx.moveTo(x,y0);ctx.lineTo(x,y1);}
        else {ctx.moveTo(x0,y);ctx.lineTo(x1,y);}
        ctx.stroke();
      }
      if (i%5===0) {
        if (vertical && x>20 && x<width-20) ctx.fillText(fmt(value,5),x,Math.min(y1+18,height-12));
        if (!vertical && y>55 && y<height-24) ctx.fillText(fmt(value,5),Math.max(x0-7,32),y+4);
      }
    }
  }
  if (x0>0 && y1<height && x0<width && y1>0) {
    ctx.font='bold 11px system-ui,sans-serif';ctx.textAlign='center';
    ctx.lineWidth=2;
    for (const [dx,dy,c,label] of [[30,0,'#c54724','X'],[0,-30,'#007e74','Y']]) {
      ctx.beginPath();ctx.strokeStyle=c;ctx.fillStyle=c;
      ctx.moveTo(x0,y1);ctx.lineTo(x0+dx,y1+dy);ctx.stroke();
      ctx.fillText(label,x0+dx*1.3,y1+dy*1.3+4);
    }
  }

  ctx.save();
  ctx.translate(sx(0),sy(0));ctx.scale(scale,-scale);
  ctx.lineJoin='round';ctx.lineCap='round';
  const notices=new Set();
  let visible=0;
  for (const p of parts) {
    if (!p.check.checked || !p.slice) continue;
    visible++;
    const {path,note}=p.slice;
    if (note) notices.add(note);
    else {
      ctx.fillStyle=p.color;ctx.globalAlpha=.84;
      ctx.fill(path,'evenodd');ctx.globalAlpha=1;
    }
    ctx.strokeStyle=note?'#b7461f':'#192f38';
    ctx.lineWidth=(note?2:1.5)/scale;
    ctx.stroke(path);
  }
  ctx.restore();
  el('status').textContent=max[2]===0 ? 'No section at zero build height' : visible ? (notices.size ? [...notices].join(' · ')+' shown as lines':'')
    : parts.some(p=>p.check.checked) ? 'No visible parts at this height' : 'All parts hidden';
}

function resize() {
  width=Math.max(canvas.clientWidth,120);height=Math.max(canvas.clientHeight,140);
  const ratio=Math.min(devicePixelRatio||1,2);
  canvas.width=Math.round(width*ratio);canvas.height=Math.round(height*ratio);
  if (mode || !center) fit(mode||'bed'); else draw();
}
function zoom(amount, x=width/2, y=height/2+14) {
  if (orbiting) return renderer.zoom(amount);
  const base=Math.min((width-88)/bed[0],(height-110)/bed[1]);
  const next=Math.max(base*.5,Math.min(scale*amount,Math.max(base*100,200)));
  center[0]+=(x-width/2)*(1/scale-1/next);
  center[1]-=(y-height/2-14)*(1/scale-1/next);
  mode=null;scale=next;draw();
}
canvas.addEventListener('wheel',e=>{
  e.preventDefault();zoom(e.deltaY<0?1.18:1/1.18,e.offsetX,e.offsetY);
},{passive:false});
canvas.onpointerdown=e=>{
  canvas.setPointerCapture(e.pointerId);
  drag={x:e.clientX,y:e.clientY,origin:[...center]};
};
canvas.onpointermove=e=>{
  if (!drag) return;
  mode=null;
  center=[drag.origin[0]-(e.clientX-drag.x)/scale,drag.origin[1]+(e.clientY-drag.y)/scale];
  draw();
};
canvas.onlostpointercapture=()=>{drag=null};
el('out').onclick=()=>zoom(1/1.4);
el('in').onclick=()=>zoom(1.4);
el('bed').onclick=()=>fit('bed');
el('model').onclick=()=>fit('model');
