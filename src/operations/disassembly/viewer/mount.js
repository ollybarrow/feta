// A mount review has its own clock. Never feed its offset into disassembly,
// the assembled scene, or an exported animation.
const payload=mount && lookup.get(mount.part);
let mounting=false, seconds=0, pull=null, pixelsPerMetre=1;
const ease=t=>t*t*(3-2*t);
const ramp=(t,a,b)=>ease(clamp((t-a)/(b-a),0,1));
const mix=(a,b,t)=>a+(b-a)*t;
const zoomIn=()=>ramp(seconds,6,9);
function mountAngles() {
  yaw=mix(.67,.20,zoomIn());
  pitch=mix(.32,.19,zoomIn());
}
function rewindMount() {
  fallen=false;
  seconds=0;
  pull=null;
  pausedStep=null;
  playing=0;
  closeEditor();
  selected=null;
  resetCamera();
  update();
}
// If two frames miss even 12 fps, reduce only the moving 3D buffer.
let lateFrames=0;
function runMount(goal) {
  lateFrames=0;
  pull=null;
  pin.classList.remove('moving');
  closeEditor();
  clearHover();
  selected=null;
  pausedStep=null;
  targetStep=goal;
  playing=Math.sign(goal-seconds);
  last=performance.now();
  update();
}
function toggleMount() {
  if(dropping()) return pauseDrop();
  if(fallen) return resetDrop();
  if(playing) {
    playing=0;
    pausedStep=targetStep;
    update();
  } else runMount(pausedStep??(seconds===mount.durationS?0:mount.durationS));
}
function advanceMount(now) {
  // Wall-clock time avoids accumulating a delay on slow WebGL devices.
  const dt=Math.max(now-last,0)/1000;
  if(dt>1/12) lateFrames++;
  seconds+=playing*Math.min(dt,Math.abs(targetStep-seconds));
  last=Math.max(now,last);
  if(reduced.matches || Math.abs(seconds-targetStep)<1e-6) {
    seconds=targetStep;
    playing=0;
  }
  if(!$('orbit').classList.contains('moved')) mountAngles();
  if(playing) draw();
}
function mountOffset(t) {
  const {offsetsM, timesS}=mount;
  let offset=offsetsM[0];
  for(let i=1;i<timesS.length;i++) {
    const f=ramp(t,timesS[i-1],timesS[i]);
    offset=offset.map((v,k)=>mix(v,offsetsM[i][k],f));
  }
  return offset;
}

// Drag along the verified +Y extraction lane. A partial pull returns to
// the seat. Only a full lift can hand off to the outward withdrawal.
function startTug(e) {
  if(fallen || e.shiftKey || !mounting || pull || playing || seconds!==mount.durationS || fingers.size!==1) return;
  if(renderer(true,e.offsetX,e.offsetY,false)!==payload) return;
  pull={id:e.pointerId,y:e.clientY,amount:0};
}
function tug(e) {
  if(!pull || pull.id!==e.pointerId) return false;
  const max=mount.offsetsM[1][1];
  pull.amount=clamp((pull.y-e.clientY)/(pixelsPerMetre*Math.max(.2,Math.cos(pitch))),0,max);
  if(!editor.hidden) closeEditor();
  pull.armed=!!mount.drop && pull.amount===max;
  pin.classList.toggle('moving',!pull.armed);
  clearHover();
  draw();
  return true;
}
function releaseTug(commit) {
  if(!pull || pull.id===undefined) return;
  if(commit && pull.armed) return beginDrop(true);
  if(commit && pull.amount && !reduced.matches)
    pull={amount:pull.amount,height:pull.amount,lift:0,release:performance.now()};
  else pull=null;
  if(!pull) pin.classList.remove('moving');
  draw();
}
function advanceTug(now) {
  if(dropping()) return advanceDrop(now);
  if(pull.id!==undefined) return;
  const dt=Math.max(now-pull.release,0)/1000;
  pull.amount=dt<pull.lift ? pull.height*ramp(dt,0,pull.lift)
    : Math.max(0,pull.height-4.905*(dt-pull.lift)**2);
  if(dt>=pull.lift && pull.amount===0) {
    pull=null;
    pin.classList.remove('moving');
  }
  draw();
}
function mountLabel() {
  if(fallen) return 'Reset';
  return seconds===mount.durationS?'Lower':'Hang';
}
function mountAction(button) {
  if(dropping()) return closeEditor();
  if(fallen) return resetDrop();
  if(seconds===mount.durationS && button===action && !reduced.matches) {
    if(mount.drop) return beginDrop(false);
    setSpin(false);
    pull={height:mount.offsetsM[1][1]*.8,amount:0,lift:.65,release:performance.now()};
    pin.classList.add('moving');
    draw();
  } else runMount(seconds===mount.durationS?0:mount.durationS);
}
$('action').onpointerenter=()=>{
  if(mounting && !playing && !rotating) {hoverPart=payload;draw();}
};
$('action').onpointerleave=()=>{
  if(mounting) {clearHover();draw();}
};
function mountPin() {
  const [x,y,z]=payload.center;
  const [w,h,d]=payload.half;
  return pointOnPart(payload,[x+w*.31,y+h*.44,z-d*.45]);
}
