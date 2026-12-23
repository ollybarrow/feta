// On CPU WebGL drivers the read/submit loop can cost hundreds of ms per
// frame. During continuous motion, draw directly into the guides canvas.
// Keep WebGL as the source of truth for picks, pauses and settled views.
function softwareMotion(gl) {
  // Limit per-frame triangle work. Packed ImageData writes require RGBA
  // with red in the low byte. Otherwise use the standard WebGL path.
  if(!mount || parts.reduce((sum,p)=>sum+p.indices.length,0)>120000) return false;
  if(new Uint8Array(new Uint32Array([1]).buffer)[0]!==1) return false;
  const info=gl.getExtension('WEBGL_debug_renderer_info');
  const driver=gl.getParameter(info?.UNMASKED_RENDERER_WEBGL||gl.RENDERER);
  return /swiftshader|llvmpipe|softpipe|software rasterizer/i.test(driver);
}

function motionBuffer(width,height) {
  const image=ctx.createImageData(width,height), n=width*height;
  return {width,height,image,color:new Uint32Array(image.data.buffer),
    depth:new Float32Array(n),ids:new Uint8Array(n),vertex:new Float64Array(9),
    light:new Int32Array(n),receivers:new Float32Array(n),
    mx:(width-1)/2,my:(height-1)/2};
}

function motionLight({x,floor,wall,size}) {
  return {width:192,height:160,mx:95.5,my:55.5,origin:[x,floor,wall],scale:1/size,
    vertex:new Float64Array(9),depth:new Float32Array(192*160),
    weight:new Float32Array(192*160),front:new Float32Array(192*160),
    axes:[[30,0,10.8],[0,-160/5.2,.87*160/5.2],[0,0,1/size]]};
}

// Filter occlusion in light space once per pose. The comparison against the
// receiver depth keeps front-facing walls and distant furniture unshadowed.
function motionFilter({depth,weight,front}) {
  for(let i=193;i<depth.length-193;i++) {
    if(i%192===0 || i%192===191) continue;
    const a=depth[i-192],b=depth[i-1],c=depth[i],d=depth[i+1],e=depth[i+192];
    front[i]=Math.max(a,b,c,d,e)-.008;
    weight[i]=1-.05*((a>0)+(b>0)+(c>0)*2+(d>0)+(e>0));
  }
}
function motionShade({light,receivers,color},{weight,front}) {
  for(let i=0;i<color.length;i++) {
    const u=light[i];
    if(u<0 || front[u]<=0 || front[u]<=receivers[i]) continue;
    const pixel=color[i], k=weight[u];
    color[i]=0xff000000|((pixel&255)*k)|((pixel>>8&255)*k<<8)|((pixel>>16&255)*k<<16);
  }
}

function motionRenderer(furniture,localProps) {
  const {room,ridge}=mount;
  const backdrop=motionRoom(room), light=motionLight(room);
  const human=roomMesh(7,5);
  let frame,shell,view,pose,actor;
  motionMesh(light,localProps.data,'decor');
  for(const part of parts) if(part!==payload) motionPart(light,part);
  const staticShadow=light.depth.slice();
  function relight(key) {
    if(pose===key) return;
    pose=key;
    light.depth.set(staticShadow);
    motionPart(light,payload);
    if(ridge) {
      if(seconds!==actor) {
        actor=seconds;
        drawHandler(human,room,payload.moved,seconds);
      }
      motionMesh(light,human.data,'actor');
    }
    motionFilter(light);
  }
  return (camera,axes,scale,w,h,warm=false)=>{
    // Keep raster cost bounded across high-DPI displays and phone rotations.
    const ratio=Math.min(1,Math.sqrt(120000/(w*h)));
    const width=Math.max(1,Math.round(w*ratio)), height=Math.max(1,Math.round(h*ratio));
    if(!frame || frame.width!==width || frame.height!==height) {
      frame=motionBuffer(width,height);
      shell=new Uint32Array(width*height);
      view=null;
    }
    frame.origin=camera.origin;
    frame.axes=axes;
    frame.scale=scale*ratio;
    const key=[camera.origin,camera.basis,scale].join(',');
    if(key!==view) {
      view=key;
      backdrop(frame);
      frame.depth.fill(-Infinity);
      motionMesh(frame,furniture.data,'decor');
      for(let i=0;i<frame.depth.length;i++) if(frame.depth[i]>-Infinity) frame.light[i]=-1;
      shell.set(frame.color);
    } else frame.color.set(shell);
    relight(camera.pose);
    motionShade(frame,light);
    frame.ids.fill(0);
    frame.depth.fill(-Infinity);
    for(const p of parts) motionPart(frame,p);
    if(ridge) {
      motionMesh(frame,human.data,'actor');
      motionPattern(frame);
    }
    motionEdges(frame,hoverPart||selected);
    if(warm) return;
    if(overlay.width!==width || overlay.height!==height) {
      overlay.width=width;
      overlay.height=height;
    }
    ctx.putImageData(frame.image,0,0);
  };
}
