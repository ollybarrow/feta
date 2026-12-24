// Labels follow the rest-pose locations through orbit, pan and zoom. The
// canvas is in CSS pixels. Only the label is rounded, never the stored points.
const dimNumber=value=>Number(value.toFixed(3));
function measureInfo() {
  const done=marks.length===2;
  $('rowStart').hidden=!!marks.length || parts.length<3;
  $('measureResult').hidden=!done;
  $('placeB').hidden=!done || marks[0].p===marks[1].p || measurement().distanceMm===0;
  $('snap').hidden=done;
  $('clearMeasure').disabled=!marks.length;
  $('endpoints').hidden=!marks.length;
  $('measureHint').textContent=done?'':'Tap a surface or use the arrow keys and Enter.';
  $('spanLabel').textContent=marks.length?'Pick point B':'Pick point A';
  [...$('endpoints').children].forEach((slot,i)=>{
    const m=marks[i];
    slot.hidden=!m;
    if(!m) return;
    slot.title=m.p.name+' · '+m.pointM.map(x=>dimNumber(x*1000)).join(', ')+' mm';
    slot.lastChild.textContent=m.p.name+' · '+m.kind;
  });
  if(!done) return;
  const {distanceMm,deltaMm}=measurement();
  $('spanLabel').textContent=dimNumber(distanceMm)+' mm';
  $('components').querySelectorAll('span').forEach((node,i)=>{
    const value=dimNumber(deltaMm[i]);
    node.textContent=(value>0?'+':'')+value;
  });
}

// Keep both the endpoint square and its letter clear of the readout.
function labelPosition(x,y,u,v,width,w,h) {
  const cx=(x+u)/2, cy=(y+v)/2;
  if(Math.abs(u-x)>width+64 || Math.abs(v-y)>104) return [cx,cy];
  const right=Math.max(x,u)+width/2+38, left=Math.min(x,u)-width/2-38;
  if(right+width/2<w-4) return [right,cy];
  if(left-width/2>4) return [left,cy];
  const bottom=Math.max(y,v)+48, top=Math.min(y,v)-54;
  return [cx,bottom<h-18?bottom:top];
}

function drawDimension(project,w,h) {
  if(rowEdit) return drawRow(project,w,h);
  if(placement) return drawPlacement(project,w,h);
  const points=marks.map(m=>project(m.pointM));
  if(probeHit) points.push(project(probeHit.pointM));
  ctx.save();
  ctx.lineCap='round';
  ctx.textAlign='center';
  ctx.textBaseline='middle';
  const blue='#244fe4';
  function stroke(color,width) {
    ctx.strokeStyle=color;
    ctx.lineWidth=width;
    ctx.stroke();
  }
  if(points.length===2) {
    const [[x,y],[u,v]]=points;
    ctx.beginPath();
    ctx.moveTo(x,y);
    ctx.lineTo(u,v);
    stroke('#fff',4);
    if(probeHit) ctx.setLineDash([6,5]);
    stroke(blue,2);
    ctx.setLineDash([]);
    const length=probeHit?Math.hypot(...sub(probeHit.pointM,marks[0].pointM))*1000:measurement().distanceMm;
    const label=dimNumber(length)+' mm';
    ctx.font='600 13px '+getComputedStyle(document.body).fontFamily;
    const width=ctx.measureText(label).width+22;
    const [cx,cy]=labelPosition(x,y,u,v,width,w,h);
    if(cx!==(x+u)/2 || cy!==(y+v)/2) {
      ctx.beginPath();
      ctx.moveTo((x+u)/2,(y+v)/2);
      ctx.lineTo(cx,cy);
      stroke('#fff',3);
      stroke(blue,1);
    }
    ctx.fillStyle=blue;
    ctx.beginPath();
    ctx.roundRect(cx-width/2,cy-14,width,28,8);
    ctx.fill();
    ctx.fillStyle='white';
    ctx.fillText(label,cx,cy+.5);
  }
  points.forEach(([x,y],i)=>{
    const m=marks[i]||probeHit;
    const colour=i?'#077966':blue;
    ctx.beginPath();
    if(m.kind==='vertex') ctx.rect(x-4.5,y-4.5,9,9);
    else ctx.arc(x,y,5,0,Math.PI*2);
    ctx.fillStyle=colour;
    ctx.fill();
    stroke('#fff',2);
    const offset=i?1:-1;
    const dx=clamp(x+offset*17,13,w-13), dy=y<36?y+24:y-24;
    ctx.beginPath();
    ctx.arc(dx,dy,11,0,Math.PI*2);
    ctx.fill();
    stroke('#fff',1.5);
    ctx.fillStyle='white';
    ctx.font='bold 12px sans-serif';
    ctx.fillText(i?'B':'A',dx,dy+.5);
  });
  if(probeCursor) {
    const [x,y]=probeCursor;
    ctx.beginPath();
    ctx.moveTo(x-10,y); ctx.lineTo(x+10,y);
    ctx.moveTo(x,y-10); ctx.lineTo(x,y+10);
    stroke('#fff',3);
    stroke('#17243d',1);
  }
  ctx.restore();
}
