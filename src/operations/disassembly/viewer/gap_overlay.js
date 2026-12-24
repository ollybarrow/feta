// Project the two closest surface points even if the witnesses are hidden
// inside the model. An offset leader keeps subpixel gaps legible.
function drawGap(project,w,h) {
  const hit=placement.gap.result;
  if(!hit) return;
  const [a,b]=hit.points.map(project);
  const cx=(a[0]+b[0])/2, cy=(a[1]+b[1])/2;
  const color=hit.mm<.0005?'#af4f0c':'#05695c';
  ctx.save();
  ctx.font='bold 13px '+getComputedStyle(document.body).fontFamily;
  const text=dimNumber(hit.mm)+' mm';
  const width=ctx.measureText(text).width+24;
  const panelTop=$('placement').getBoundingClientRect().top-canvas.getBoundingClientRect().top;
  const right=cx+width/2+38;
  const x=clamp(right+width/2<w-50?right:cx-width/2-38,width/2+4,w-width/2-4);
  const y=clamp(cy<54?cy+46:cy-36,20,Math.max(20,Math.min(panelTop,h)-22));
  function line(p,q,size,ink) {
    ctx.beginPath();
    ctx.moveTo(...p);
    ctx.lineTo(...q);
    ctx.strokeStyle=ink;
    ctx.lineWidth=size;
    ctx.stroke();
  }
  line([cx,cy],[x,y],3,'white');
  line([cx,cy],[x,y],1,color);
  line(a,b,5,'white');
  line(a,b,2.5,color);
  for(const p of [a,b]) {
    ctx.beginPath();
    ctx.arc(...p,5,0,Math.PI*2);
    ctx.fillStyle=color;
    ctx.fill();
    ctx.strokeStyle='white';
    ctx.lineWidth=2;
    ctx.stroke();
  }
  ctx.beginPath();
  ctx.roundRect(x-width/2,y-14,width,28,9);
  ctx.fillStyle=color;
  ctx.fill();
  ctx.fillStyle='white';
  ctx.textAlign='center';
  ctx.textBaseline='middle';
  ctx.fillText(text,x,y+.5);
  ctx.restore();
}
