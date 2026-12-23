// Compose the verified +Y extraction with a +Z withdrawal above all fixed
// parts. The spin begins only after the entire swept cylinder is in front.
let fallen=false;
const dropping=()=>pull?.drop===true;
function turnX([x,y,z],angle) {
  const c=Math.cos(angle), s=Math.sin(angle);
  return [x,c*y-s*z,s*y+c*z];
}
function pointOnPart(p,restPoint) {
  const offset=turnX(sub(restPoint,p.center),p.tilt||0);
  return p.moved.map((v,k)=>v+offset[k]);
}
function beginDrop(manual) {
  closeEditor();
  setSpin(false);
  clearHover();
  clearTimeout(fadeTimer);
  pin.classList.remove('moving');
  const lift=manual?0:.39;
  lateFrames=0;
  pull={drop:true,release:performance.now(),lift,launch:lift+.30,elapsed:0,paused:false};
  if(reduced.matches) finishDrop();
  draw();
}
function finishDrop() {
  pull=null;
  fallen=true;
  pin.classList.remove('moving');
}
function resetDrop() {
  closeEditor();
  clearHover();
  fallen=false;
  pull=null;
  pin.classList.remove('moving');
  draw();
}
function pauseDrop() {
  pull.paused=!pull.paused;
  if(!pull.paused) pull.release=performance.now()-pull.elapsed*1000;
  draw();
}
function advanceDrop(now) {
  if(pull.paused) return;
  const elapsed=Math.max(0,(now-pull.release)/1000);
  if(elapsed-pull.elapsed>1/12) lateFrames++;
  pull.elapsed=elapsed;
  const end=mount.drop.landingKeys.at(-1)[0];
  if(reduced.matches || pull.elapsed>=pull.launch+Math.max(end,mount.drop.impactS+.45))
    finishDrop();
  else draw();
}

// Follow the headless trajectory in wall-clock time. Between contact samples,
// recompute support from the extreme vertices so a rotating corner stays up.
function flightPose(t) {
  const {spinRadS,gravityMps2,landingKeys,impactS,profileYZ}=mount.drop;
  const above=payload.center[1]-mount.room.floor;
  let angle=spinRadS*t, height=above+mount.offsetsM[1][1]-gravityMps2*t*t/2;
  if(t>=impactS) {
    const index=landingKeys.findIndex(k=>k[0]>t);
    if(index<0) [,height,angle]=landingKeys.at(-1);
    else {
      const a=landingKeys[index-1], b=landingKeys[index];
      const u=(t-a[0])/(b[0]-a[0]);
      height=mix(a[1],b[1],u);
      angle=mix(a[2],b[2],u);
    }
  }
  const c=Math.cos(angle), s=Math.sin(angle);
  for(const [y,z] of profileYZ) height=Math.max(height,z*s-y*c);
  return {dy:height-above,angle};
}
function dropPose() {
  const {impactS,outM,landingKeys}=mount.drop;
  const t=fallen?landingKeys.at(-1)[0]:pull.elapsed-pull.launch;
  if(t<0) {
    const lift=pull.lift?ramp(pull.elapsed,0,pull.lift):1;
    return {dy:mount.offsetsM[1][1]*lift,dz:outM*ramp(t,-.30,0),angle:0,follow:0};
  }
  // Ease out to the landing during free flight. Waiting until near impact
  // lets the part fall through the dock before the camera can catch up.
  const follow=fallen?1:ramp(t,impactS*.25,impactS*1.21);
  return {...flightPose(t),dz:outM,follow};
}
function dropCamera(axes,mid,h,scale,follow) {
  // Widen onto the landing so the floor and unmoved brackets remain visible.
  const floor=[0,mount.room.floor-payload.center[1],mount.drop.outM];
  const below=dot(floor,axes[1]);
  const end=Math.min(scale,.55*h/Math.max(.001,Math.abs(below)));
  mid[0]+=follow*dot(floor,axes[0])*.7;
  mid[1]=mix(mid[1],mid[1]+below+.25*h/end,follow);
  return mix(scale,end,follow);
}
function mountTitle() {
  if(dropping()) return pull.paused?'Resume':'Pause';
  return mountLabel()+' '+payload.name;
}
function actionText(p,verb) {
  if(!mounting) return verb+' '+p.name;
  if(pull?.armed) return 'Release to drop';
  if(!fallen && seconds===mount.durationS && !reduced.matches) verb='Tug';
  return verb+' the '+p.name;
}
