// Fit the complete exploded travel once per angle, so fixed parts stay put.
function inspectionFrame(axes,w,h) {
  const low=[Infinity,Infinity,Infinity], high=low.map(v=>-v);
  const spans=axes.map(abs);
  for(const p of comparing?bothRevisions:parts) {
    p.tilt=0;
    const blend=ease(clamp(time-(p.order??count),0,1));
    p.moved=p.move?.map((v,k)=>p.center[k]+v*blend) || p.center;
    if(placement?.part===p) p.moved=p.center.map((v,i)=>v+placement.shift[i]);
    const offset=rowEdit?.moves?.get(p);
    if(offset) p.moved=p.center.map((v,k)=>v+offset[k]);
    if(!guideVisible(p)) continue;
    const travels=station==='build'?time>0:station!=='guide'||p===selected;
    for(let k=0;k<3;k++) {
      const start=dot(p.center,axes[k]), end=start+(travels?dot(p.move||zero,axes[k]):0);
      const half=dot(p.half,spans[k]);
      low[k]=Math.min(low[k],Math.min(start,end)-half);
      high[k]=Math.max(high[k],Math.max(start,end)+half);
    }
  }
  const mid=low.map((v,k)=>(v+high[k])/2);
  const [dx,dy,dz]=sub(high,low);
  const bench=station==='build', fitting=station==='guide';
  // Keep both tips of long parts clear of the camera buttons on desktop.
  const side=bench && !narrow.matches ? 76 : 0;
  const width=bench||fitting ? .9 : presenting ? .71 : .82;
  // Leave the working area above the two-column editor on short screens.
  const landscape=placement && matchMedia('(max-height:480px) and (min-width:560px)').matches;
  const pad=landscape ? Math.min(196,h*.68) : bench ? Math.min(174,h*.46) : fitting||inset ? 40 : presenting ? 144 : 96;
  const shortRow=rowEdit && matchMedia('(max-height:480px) and (min-width:560px)').matches;
  const rowPad=rowEdit?Math.min(shortRow?148:236,h*.55):0;
  const roomW=Math.max(1,Math.min(w*width,w-side*2)), roomH=Math.max(1,rowEdit?(h-rowPad)*.8:h-pad);
  const scale=zoom*Math.min(roomW/Math.max(dx,1e-10),roomH/Math.max(dy,1e-10));
  if(rowEdit) mid[1]-=(rowPad-(narrow.matches && !shortRow?94:36))/2/scale;
  if(landscape) mid[1]-=Math.min(32,h*.1)/scale;
  // Preserve screen scale while moving. Extend depth for the displaced part.
  const extra=placement?2*Math.abs(dot(placement.shift,axes[2])):0;
  const travel=rowEdit?.moves?Math.max(...[...rowEdit.moves.values()].map(v=>Math.abs(dot(v,axes[2])))):0;
  return {mid,scale,dz:dz+extra+2*travel};
}

// Measure the projected edges of the actual payload, including curved tips.
// Freeze the two lens settings through manual orbit to avoid side-view zoom.
function mountLenses(positions,indices) {
  return [.67,.20].map(yaw=>{
    const right=[Math.cos(yaw),0,-Math.sin(yaw)];
    let lo=Infinity, hi=-Infinity;
    for(const i of indices) {
      const x=dot(positions[i],right);
      lo=Math.min(lo,x);
      hi=Math.max(hi,x);
    }
    return Math.max(.001,hi-lo);
  });
}
function mountFrame(axes,w,h) {
  const offset=mountOffset(seconds);
  const pose=(fallen || dropping())?dropPose():null;
  payload.tilt=pose?.angle||0;
  if(pose) {
    offset[1]=pose.dy;
    offset[2]=pose.dz;
  } else if(pull) offset[1]+=pull.amount;
  for(const p of parts) p.moved=p===payload?p.center.map((v,k)=>v+offset[k]):p.center;
  const {room,offsetsM}=mount, center=payload.center, t=zoomIn();
  const [wide,close]=payload.lenses;
  const rise=offsetsM[1][1]-offsetsM[0][1]+payload.half[1]*2;
  const height=Math.max(1,h-(inset?24:128));
  const start=Math.min((w<h*.75 ? .74 : .42)*w/wide,height/(rise*1.055));
  const end=Math.min((w<h*.75 ? .88 : .71)*w/close,height/Math.max(.001,payload.half[1]*2.8));
  // Look into the room in profile, then recentre on the reverse side.
  const side=ramp(Math.abs(axes[0][2]),.67,1);
  const around=1-ramp(axes[2][2],-.35,.8);
  let scale=mix(start,end*(1-.26*around-.18*side),t);
  const mid=axes.map(a=>dot(center,a));
  if(pose) scale=dropCamera(axes,mid,h,scale,pose.follow);
  scale*=zoom;
  pixelsPerMetre=scale;
  const dz=room.size*14;
  mid[0]-=mix(.068,.02-.186*side*axes[0][2],t)*w*zoom/scale;
  mid[1]-=mix(-offsetsM[0][1]*.47,.105*h/end,t);
  return {mid,scale,dz};
}
