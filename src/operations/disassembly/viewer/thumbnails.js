// Share the motion renderer's triangle rasterizer. Wait for the first use of
// a tile before projecting, then keep only its lighting for colour edits.
const tileSize=128;
function thumbnailSource(p) {
  if(p.stream) {
    p.tile=p.stream;
    return;
  }
  const xyz=new Float32Array(3*p.positions.length), indices=new Uint32Array(p.indices);
  for(let i=0;i<indices.length;i++) indices[i]*=3;
  for(let i=0;i<p.positions.length;i++) {
    const v=p.positions[i];
    xyz[3*i]=v[0]-p.center[0];
    xyz[3*i+1]=v[1]-p.center[1];
    xyz[3*i+2]=v[2]-p.center[2];
  }
  p.tile={xyz,indices};
}

function thumbnailFrame(p) {
  const {xyz,indices}=p.tile;
  const [w,h,d]=p.half;
  const yaw=.68, pitch=h<Math.min(w,d)*.35 ? .73 : .49;
  const horizontal=[Math.cos(yaw),0,-Math.sin(yaw)];
  const eye=[Math.sin(yaw)*Math.cos(pitch),Math.sin(pitch),Math.cos(yaw)*Math.cos(pitch)];
  const roll=h>Math.max(w,d)*1.5 ? .51 : 0;
  const vertical=cross(eye,horizontal);
  const right=horizontal.map((v,i)=>Math.cos(roll)*v+Math.sin(roll)*vertical[i]);
  const up=cross(eye,right);
  // Fit the visible mesh, including hollow shapes and unused vertex slots.
  let l=Infinity,r=-Infinity,b=Infinity,t=-Infinity;
  for(let j=0;j<indices.length;j++) {
    const i=indices[j];
    const x=xyz[i]*right[0]+xyz[i+1]*right[1]+xyz[i+2]*right[2];
    const y=xyz[i]*up[0]+xyz[i+1]*up[1]+xyz[i+2]*up[2];
    l=Math.min(l,x); r=Math.max(r,x);
    b=Math.min(b,y); t=Math.max(t,y);
  }
  const scale=tileSize*.88/Math.max(r-l,t-b,1e-12), mid=(tileSize-1)/2;
  const n=tileSize*tileSize;
  return {width:tileSize,height:tileSize,origin:zero,axes:[right,up,eye],scale,
    mx:mid-(l+r)*scale/2,my:mid+(b+t)*scale/2,depth:new Float32Array(n).fill(-Infinity),
    ids:new Uint8Array(n),color:new Uint32Array(n)};
}

function thumbnailLight(p) {
  const frame=thumbnailFrame(p);
  // Red contains the diffuse and specular terms, green isolates specular.
  // Project into scratch space without touching the current camera or pose.
  const {xyz,indices}=p.tile;
  const stream={xyz,indices,projected:new Float32Array(xyz.length)};
  motionPart(frame,{stream,center:zero,rgb:[.5,0,0],motionId:1});
  const {color,depth,axes:[r,u,e],mx,my,scale}=frame;
  const paint=p===payload && mount.ridge ? new Uint32Array(color.length) : null;
  if(paint) {
    for(let i=0;i<color.length;i++) {
      if(!color[i]) continue;
      const x=(i%tileSize-mx)/scale, y=(my-Math.floor(i/tileSize))/scale;
      const at=k=>r[k]*x+u[k]*y+e[k]*depth[i];
      paint[i]=motionPaint(at(0),at(1),at(2),0);
    }
  }
  p.tile={color,paint};
}

function thumbnail(p,canvas) {
  if(!p?.tile || !canvas) return;
  if(!p.tile.color) thumbnailLight(p);
  const rgb=canvas.closest('#compareList')?p.savedRGB:p.rgb;
  if(canvas.tile===p.tile && canvas.tint===rgb) return;
  canvas.width=canvas.height=tileSize;
  const ctx=canvas.getContext('2d'), image=ctx.createImageData(tileSize,tileSize);
  const {color,paint}=p.tile, data=image.data;
  for(let i=0;i<color.length;i++) {
    if(!color[i]) continue;
    const rim=color[i]>>8&255, light=((color[i]&255)-rim)*2, ink=paint?.[i];
    data[4*i]=(ink?(ink>>16)/255:rgb[0])*light+rim;
    data[4*i+1]=(ink?((ink>>8)&255)/255:rgb[1])*light+rim;
    data[4*i+2]=(ink?(ink&255)/255:rgb[2])*light+rim;
    data[4*i+3]=255;
  }
  ctx.putImageData(image,0,0);
  canvas.tile=p.tile;
  canvas.tint=rgb;
}
