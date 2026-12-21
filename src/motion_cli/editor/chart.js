// Authored keys can fall between video frames. Plot and seek in seconds.
function nearestSample(times,t) {
  let lo=0, hi=times.length-1;
  while (lo<hi) {
    const mid=(lo+hi)>>1;
    if (times[mid]<t) lo=mid+1;
    else hi=mid;
  }
  return lo && t-times[lo-1]<=times[lo]-t ? lo-1 : lo;
}
function clearanceBounds(canvas) {
  const {left,width,height}=canvas.getBoundingClientRect();
  return {left,width,height,start:66,span:Math.max(1,width-90)};
}
function chartTime(canvas,report,clientX) {
  const {left,start,span}=clearanceBounds(canvas);
  return report.duration*Math.max(0,Math.min(1,(clientX-left-start)/span));
}

function drawClearance(canvas,report,track,activeIndex) {
  const {start,span,width,height}=clearanceBounds(canvas);
  if (!width || height<48) return;
  const ratio=globalThis.devicePixelRatio || 1;
  canvas.width=Math.round(width*ratio);
  canvas.height=Math.round(height*ratio);
  const ctx=canvas.getContext('2d');
  ctx.scale(canvas.width/width,canvas.height/height);
  const {times,duration}=report, {samples,min,probe,violations}=track;
  const rail=10, top=22, bottom=height-21;
  const x=i => start+span*(times[i]/duration);
  const y=d => bottom-(probe ? d/probe : 0)*(bottom-top);
  const bg='#131619', pass='#76e4cb', fail='#ff856f', quiet='#9baebf';
  function line(x1,y1,x2,y2,color,weight=1) {
    ctx.beginPath();
    ctx.moveTo(x1,y1);
    ctx.lineTo(x2,y2);
    ctx.strokeStyle=color;
    ctx.lineWidth=weight;
    ctx.stroke();
  }
  ctx.fillStyle=bg;
  ctx.fillRect(0,0,width,height);
  ctx.fillStyle='#ff785623';
  for (const {first,last} of violations) {
    ctx.fillRect(x(first)-3,rail-5,x(last)-x(first)+6,bottom-rail+10);
  }

  ctx.font='11px system-ui, sans-serif';
  ctx.textBaseline='middle';
  ctx.textAlign='center';
  ctx.fillStyle=quiet;
  const ticks=span<300 ? 2 : span<620 ? 4 : 8;
  for (let i=0;i<=ticks;i++) {
    const at=start+span*i/ticks;
    line(at,rail-5,at,bottom+4,'#ffffff10');
    ctx.fillText(+(duration*i/ticks).toPrecision(4)+' s',at,height-7,47);
  }
  ctx.textAlign='right';
  const mm=d => +(d*1000).toPrecision(4)+' mm';
  line(start,rail,start+span,rail,'#ffffff14');
  ctx.fillText('>'+mm(probe),start-10,rail,52);
  line(start,bottom,start+span,bottom,'#ffffff25');
  if (bottom-y(min)>13) ctx.fillText('0',start-10,bottom);
  ctx.fillStyle='#ffb09e';
  ctx.fillText(mm(min),start-10,y(min),52);
  ctx.setLineDash([4,4]);
  line(start,y(min),start+span,y(min),'#ff997caa');
  ctx.setLineDash([]);

  // Never bridge a gap beyond the probe. Neutral joins indicate a change of
  // state between two measurements without inventing a crossing time.
  ctx.lineJoin='round';
  for (const color of [quiet,pass,fail]) {
    ctx.beginPath();
    let drawing=false;
    for (let i=1;i<samples.length;i++) {
      const a=samples[i-1], b=samples[i];
      if (!a || !b || (a.pass!==b.pass ? quiet : a.pass ? pass : fail)!==color) {
        drawing=false;
        continue;
      }
      if (!drawing) ctx.moveTo(x(i-1),y(a.distance));
      ctx.lineTo(x(i),y(b.distance));
      drawing=true;
    }
    ctx.strokeStyle=color;
    ctx.lineWidth=2;
    ctx.stroke();
  }
  function dot(i,active) {
    const sample=samples[i], at=x(i), h=sample ? y(sample.distance) : rail;
    const ink=sample ? sample.pass ? pass : fail : quiet;
    ctx.beginPath();
    ctx.arc(at,h,active ? 4.5 : 2.4,0,Math.PI*2);
    ctx.fillStyle=sample ? ink : bg;
    ctx.fill();
    ctx.strokeStyle=active ? '#fff' : sample ? bg : ink;
    ctx.lineWidth=active ? 2 : 1;
    ctx.stroke();
  }
  let last=-Infinity;
  for (let i=0;i<samples.length;i++) {
    const state=samples[i]?.pass;
    if (x(i)-last<8 && i<samples.length-1 &&
        state===samples[i-1]?.pass && state===samples[i+1]?.pass) continue;
    dot(i,false);
    last=x(i);
  }
  if (times[activeIndex]!==undefined) {
    line(x(activeIndex),rail-6,x(activeIndex),bottom+6,'#fff');
    dot(activeIndex,true);
  }
}
