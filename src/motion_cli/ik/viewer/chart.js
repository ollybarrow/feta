// Horizontal scale follows time, even with keys between frame boundaries.
function errorGraph(canvas,report,duration,jump) {
  const {tolerance,samples}=report;
  const g=canvas.getContext('2d');
  const pad=7;
  let track=null,index=0;
  function paint() {
    if (!track) return;
    const w=canvas.clientWidth,h=canvas.clientHeight;
    if (!w || !h) return;
    const ratio=Math.min(devicePixelRatio,2);
    const width=Math.round(w*ratio),height=Math.round(h*ratio);
    if (canvas.width!==width || canvas.height!==height) {
      canvas.width=width;
      canvas.height=height;
    }
    g.setTransform(width/w,0,0,height/h,0,0);
    g.clearRect(0,0,w,h);
    const peak=track.samples[track.worst].error;
    const x=time => pad+(w-pad*2)*time/duration;
    const y=err => h-pad-(h-pad*2)*err/Math.max(tolerance,peak);
    const color=peak>tolerance ? '#ff937f' : '#75e6cf';
    g.strokeStyle='#ffb064';
    g.setLineDash([4,4]);
    g.beginPath();
    g.moveTo(pad,y(tolerance));
    g.lineTo(w-pad,y(tolerance));
    g.stroke();
    g.setLineDash([]);
    g.lineJoin='round';
    g.beginPath();
    for (const [i,p] of track.samples.entries()) g.lineTo(x(samples[i].time),y(p.error));
    g.strokeStyle=color;
    g.lineWidth=1.6;
    g.stroke();
    g.lineTo(w-pad,h);
    g.lineTo(pad,h);
    g.fillStyle=color+'22';
    g.fill();
    const cursor=x(samples[index].time);
    g.lineWidth=1;
    g.fillStyle='#fff';
    g.fillRect(cursor,0,1,h);
    g.beginPath();
    g.arc(cursor,y(track.samples[index].error),3.5,0,2*Math.PI);
    g.fill();
  }
  canvas.onclick=e => jump((e.offsetX-pad)/(canvas.clientWidth-2*pad)*duration);
  new ResizeObserver(paint).observe(canvas);
  return (next,i) => { track=next; index=i; paint(); };
}
