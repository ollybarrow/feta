// The numbered markers follow the part centres. Gap leaders join the actual
// closest points, including those on the hidden side of a surface.
function drawRow(project,w,h) {
  const {order,result,before}=rowEdit;
  const font=getComputedStyle(document.body).fontFamily;
  const rect=canvas.getBoundingClientRect();
  const reserved=[];
  for(const id of ['orbit','benchCamera','compass','rowPanel']) {
    const r=$(id).getBoundingClientRect();
    if(r.width) reserved.push([r.x-rect.x+r.width/2,r.y-rect.y+r.height/2,r.width,r.height]);
  }
  ctx.save();
  ctx.textAlign='center';
  ctx.textBaseline='middle';
  function line(a,b,colour) {
    ctx.beginPath();
    ctx.moveTo(...a);
    ctx.lineTo(...b);
    ctx.lineWidth=4;
    ctx.strokeStyle='#fff';
    ctx.stroke();
    ctx.lineWidth=2;
    ctx.strokeStyle=colour;
    ctx.stroke();
  }
  function badge(x,y,width,colour,text) {
    ctx.beginPath();
    ctx.roundRect(x-width/2,y-11,width,22,Math.min(width/2,9));
    ctx.lineWidth=3;
    ctx.strokeStyle='#fff';
    ctx.stroke();
    ctx.fillStyle=colour;
    ctx.fill();
    ctx.fillStyle='white';
    ctx.fillText(text,x,y+.5);
    reserved.push([x,y,width,22]);
  }
  const free=(x,y,width)=>x>width/2 && x<w-width/2 && y>11 && y<h-11 &&
    reserved.every(([u,v,d,t])=>Math.abs(x-u)>(width+d)/2+3 || Math.abs(y-v)>t/2+14);
  ctx.font='bold 12px '+font;
  order.forEach((p,i)=>{
    const [x,y]=project(p.moved);
    const fixed=order.length>=3 && (i===0 || i===order.length-1);
    if(free(x,y,24)) badge(x,y,24,fixed?'#242c40':'#2453eb',String(i+1));
  });
  if(result) for(const hit of before?result.before:result.hits) {
    const [a,b]=hit.points.map(project);
    const ink=before?'#4b5b7c':'#05695c';
    line(a,b,ink);
    const x=(a[0]+b[0])/2, y=(a[1]+b[1])/2;
    const label=dimNumber(hit.mm)+' mm';
    const width=ctx.measureText(label).width+20;
    const dx=width/2+22;
    for(const [u,v] of [[x+dx,y],[x-dx,y],[x,y-29],[x,y+29]]) {
      if(!free(u,v,width)) continue;
      line([x,y],[u,v],ink);
      badge(u,v,width,ink,label);
      break;
    }
  }
  ctx.restore();
}
