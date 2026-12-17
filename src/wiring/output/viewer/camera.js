const views={iso:[.43,.72],top:[0,Math.PI/2],front:[0,0],side:[Math.PI/2,0]};
let [yaw,pitch]=views.iso;
let scale=1, shift=[0,0], width=1,height=1, hit=[],queued=false, panMode=false;
function project(p) {
  const [x,y,z]=minus(p,center);
  const c=Math.cos(yaw),s=Math.sin(yaw),t=Math.sin(pitch),u=Math.cos(pitch);
  const d=x*s+z*c;
  return [width/2+shift[0]+scale*(x*c-z*s),height/2+shift[1]+scale*(d*t-y*u),d*u+y*t];
}
function fit() {
  width=el('stage').clientWidth;
  height=el('stage').clientHeight;
  shift=[0,0]; scale=1;
  let left=Infinity,right=-Infinity,top=Infinity,bottom=-Infinity;
  function include(p) {
    const [x,y]=project(p);
    left=Math.min(left,x);right=Math.max(right,x);top=Math.min(top,y);bottom=Math.max(bottom,y);
  }
  for(const h of housings) h.corners.forEach(include);
  for(const t of channels.values()) for(const box of t.boxes) box.corners.forEach(include);
  for(const w of wires) w.points_mm.forEach(include);
  if(!isFinite(left)) include(zero);
  scale=Math.min(Math.max(130,width-120)/Math.max(right-left,1),Math.max(130,height-174)/Math.max(bottom-top,1));
  shift=[scale*(width-left-right)/2,scale*(height-top-bottom)/2+10];
  schedule();
}
function zoom(factor,x=width/2,y=height/2) {
  const next=Math.max(.0000000001,Math.min(scale*factor,10000));
  shift[0]+=(x-width/2-shift[0])*(1-next/scale);
  shift[1]+=(y-height/2-shift[1])*(1-next/scale);
  scale=next;
  schedule();
}
function schedule() {
  if(queued) return;
  queued=true;
  requestAnimationFrame(()=>{queued=false; if(!viewTable) draw()});
}
