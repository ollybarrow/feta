function segment(a,b,color,size,dy=0) {
  ctx.strokeStyle=color;ctx.lineWidth=size;
  ctx.beginPath();ctx.moveTo(a[0],a[1]+dy);ctx.lineTo(b[0],b[1]+dy);ctx.stroke();
}
function circle(p,r,fill) {
  ctx.fillStyle=fill;
  ctx.beginPath();ctx.arc(p[0],p[1],r,0,Math.PI*2);ctx.fill();
}
function related(item) {
  if(!selected || selected===data) return match(item);
  if(selected===item) return true;
  if(isTray(selected)) return isWire(item);
  if(isTray(item)) return isWire(selected);
  const wire=isWire(selected)?selected:item;
  const end=wire===item?selected:item;
  return isWire(wire) && (endpoints.get(wire.from)===end || endpoints.get(wire.to)===end);
}
const faces=[[0,1,3,2],[4,5,7,6],[0,1,5,4],[2,3,7,6],[0,2,6,4],[1,3,7,5]];
function draw() {
  const ratio=Math.min(devicePixelRatio||1,2);
  const w=Math.round(width*ratio),h=Math.round(height*ratio);
  if(canvas.width!==w || canvas.height!==h) {canvas.width=w;canvas.height=h}
  ctx.setTransform(ratio,0,0,ratio,0,0);
  ctx.clearRect(0,0,width,height);
  ctx.lineCap=ctx.lineJoin='round';
  const pieces=[];
  hit=[];
  for(const wire of wires) {
    const size=Math.min(64,Math.max(3,outside(wire)*scale));
    const on=related(wire);
    let a=project(wire.points_mm[0]);
    for(let i=1;i<wire.points_mm.length;i++) {
      const b=project(wire.points_mm[i]);
      pieces.push({item:wire,a,b,size,on,z:(a[2]+b[2])/2});
      a=b;
    }
  }
  const tags=[],rims=[];
  for(const [item,{center,boxes}] of channels) {
    const on=related(item),points=[];
    for(const box of boxes) {
      const corners=box.corners.map(project);
      points.push(...corners);
      if(box!==boxes[0]) rims.push({item,on,points:[corners[2],corners[3],corners[7],corners[6]]});
      for(const f of faces) {
        const pts=f.map(i=>corners[i]);
        pieces.push({item,pts,on,tray:true,z:pts.reduce((n,p)=>n+p[2]/4,0)});
      }
    }
    tags.push({item,p:project(center),on,points});
  }
  for(const {c,corners,center} of housings) {
    const points=corners.map(project);
    const on=related(c);
    if(c.kind!=='anchor') {
      for(const f of faces) {
        const pts=f.map(i=>points[i]);
        pieces.push({item:c,pts,on,z:pts.reduce((n,p)=>n+p[2]/4,0)});
      }
    }
    for(const pin of c.pins) {
      const a=project(pin.at_mm);
      pieces.push({item:c,a,on,size:Math.max(2,Math.min(14,c.pitch_mm*scale*.22)),z:a[2]+.0001});
    }
    tags.push({item:c,p:project(center),on,points});
  }
  // Draw inactive paths first so a selected conductor can be traced through crossings.
  pieces.sort((a,b)=>(!!b.tray)-(!!a.tray) || a.on-b.on || a.z-b.z);
  // Stroke the silhouettes before the fills so every bend has a continuous jacket.
  for(const {a,b,item,size,on} of pieces) if(b) {
    ctx.globalAlpha=on?1:.18;
    segment(a,b,selected===item?'#fae6bd':'#71869a',size+(selected===item?3:1.6));
    segment(a,b,'#05101b',size+.8);
  }
  for(const part of pieces) {
    const {a,b,item,size,pts,on}=part;
    ctx.globalAlpha=on?1:.18;
    if(b) {
      if(Math.max(a[0],b[0])<-size||Math.min(a[0],b[0])>width+size||
         Math.max(a[1],b[1])<-size||Math.min(a[1],b[1])>height+size) continue;
      // Cutaway view: draw the sleeve around the insulated wire colour.
      const cover=sleeve(item);
      if(cover) segment(a,b,cover.color,size);
      segment(a,b,item.color,cover?size*item.diameter_mm/outside(item):size);
      segment(a,b,'#ffffff3d',size*.27,-size*.17);
      hit.push(part);
    } else if(pts) {
      if(part.tray) ctx.globalAlpha*=item===selected ? .58 : .34;
      ctx.beginPath();
      for(const p of pts) ctx.lineTo(p[0],p[1]);
      ctx.closePath();
      ctx.fillStyle=item.color;ctx.fill();
      const normal=cross(minus(pts[1],pts[0]),minus(pts[3],pts[0]));
      const shade=Math.abs(normal[2])/Math.max(.00001,Math.hypot(...normal));
      ctx.fillStyle=shade>.75?'#ffffff28':'#020c2444';
      ctx.fill();ctx.lineWidth=1;ctx.strokeStyle=part.tray&&item===selected?'#ffb78e':'#bdcedca3';ctx.stroke();
      hit.push(part);
    } else {
      circle(a,size+1,'#273644');circle(a,size,'#ebbd72');
      hit.push(part);
    }
  }
  // Keep the opening visible even when a wire projects onto the near wall.
  for(const {item,on,points} of rims) {
    ctx.globalAlpha=on ? .66 : .15;
    for(let i=0;i<4;i++) segment(points[i],points[(i+1)%4],item===selected?'#ffb78e':'#d2dfea',1);
  }
  ctx.globalAlpha=1;
  if(isWire(selected)&&el('details').querySelector('details[open]')) {
    for(const via of selected.via_mm) {
      const p=project(via);
      circle(p,5,'#101c29');circle(p,4,'#ffb78e');circle(p,2,'#101c29');
    }
  }
  ctx.font='600 12px system-ui';
  ctx.textAlign='center';ctx.textBaseline='middle';
  const occupied=[];
  tags.sort((a,b)=>b.on-a.on);
  for(const {item,p,on,points} of tags) {
    const label=item.name.length>20?item.name.slice(0,19)+'…':item.name;
    const tw=Math.ceil(ctx.measureText(label).width)+20;
    const x=Math.max(tw/2+6,Math.min(width-tw/2-6,p[0]));
    if(p[0]<0 || p[0]>width || p[1]<0 || p[1]>height) continue;
    const top=Math.min(...points.map(pt=>pt[1]))-26;
    const bottom=Math.max(...points.map(pt=>pt[1]))+26;
    const y=[top,bottom,top-30,bottom+30].find(y=>y>62 && y<height-35 &&
      occupied.every(q=>Math.abs(q.y-y)>27 || Math.abs(q.x-x)>(tw+q.tw)/2+4));
    if(y===undefined) continue;
    occupied.push({x,y,tw});
    ctx.globalAlpha=on?1:.48;
    segment([x,y],p,'#9dafc3',1);
    ctx.fillStyle=item===selected?'#ffb78e':'#e6edf5';
    ctx.beginPath();ctx.roundRect(x-tw/2,y-12,tw,24,5);ctx.fill();
    ctx.fillStyle='#102033';ctx.fillText(label,x,y);
    hit.push({item,x,y,tw});
  }
  ctx.globalAlpha=1;
  const origin=[42,height-41],mid=project(center);
  for(const [i,color] of ['#ff927b','#88cd92','#7bbcff'].entries()) {
    const unit=project(center.map((v,k)=>v+(i===k?1:0)));
    const dir=minus(unit,mid).map(v=>v/scale);
    if(Math.hypot(dir[0],dir[1])<.3) continue;
    segment(origin,plus(origin,dir,21),color,1.8);
    ctx.fillStyle=color;ctx.fillText('XYZ'[i],...plus(origin,dir,31));
  }
  const unit=10**Math.floor(Math.log10(84/scale));
  const span=[5,2,1].find(v=>scale*unit*v<=84)*unit;
  el('ruler').style.width=span*scale+'px';
  el('unit').textContent=(span<.01?span.toPrecision(1):fmt(span))+' mm';
}
