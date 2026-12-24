// Upload one static, flat-shaded vertex stream per part. Only transforms and
// selection uniforms change during playback, including the picking pass.
const dot=(a,b)=>a[0]*b[0]+a[1]*b[1]+a[2]*b[2];
const sub=(a,b)=>a.map((v,k)=>v-b[k]);
const abs=a=>a.map(Math.abs);
const cross=(a,b)=>[a[1]*b[2]-a[2]*b[1],a[2]*b[0]-a[0]*b[2],a[0]*b[1]-a[1]*b[0]];
function upload(gl,p,id,software) {
  const {positions,indices}=p;
  const low=[Infinity,Infinity,Infinity], high=low.map(x=>-x);
  for(const index of indices) {
    const point=positions[index];
    for(let k=0;k<3;k++) {
      low[k]=Math.min(low[k],point[k]);
      high[k]=Math.max(high[k],point[k]);
    }
  }
  p.center=low.map((v,k)=>(v+high[k])/2);
  p.half=low.map((v,k)=>(high[k]-v)/2);
  if(p===payload) p.lenses=mountLenses(positions,indices);
  const data=new Float32Array(indices.length*6);
  for(let i=0;i<indices.length;i+=3) {
    const a=positions[indices[i]], b=positions[indices[i+1]], c=positions[indices[i+2]];
    const normal=cross(sub(b,a),sub(c,a));
    const length=Math.hypot(...normal)||1;
    for(let j=i;j<i+3;j++) for(let k=0;k<3;k++) {
      data[j*6+k]=positions[indices[j]][k]-p.center[k];
      data[j*6+3+k]=normal[k]/length;
    }
  }
  if(software) p.stream=motionGeometry(p,id);
  thumbnailSource(p);
  if(parts[id]===p) p.geometry=p.tile;
  p.length=indices.length;
  p.buffer=gl.createBuffer();
  gl.bindBuffer(gl.ARRAY_BUFFER,p.buffer);
  gl.bufferData(gl.ARRAY_BUFFER,data,gl.STATIC_DRAW);
  p.rgb=[1,3,5].map(i=>parseInt(p.color.slice(i,i+2),16)/255);
  p.pick=[(id+1)/255,0,0];
  delete p.positions;
  delete p.indices;
}

function initRenderer() {
  const gl=canvas.getContext('webgl',{alpha:true,antialias:true});
  if(!gl) throw Error('WebGL unavailable');
  const ids=partIds(gl);
  const program=modelProgram(gl);
  gl.enable(gl.DEPTH_TEST);
  gl.disable(gl.DITHER);
  const uniforms={};
  for(const key of ['basis','center','scale','color','highlight','pick','tilt'])
    uniforms[key]=gl.getUniformLocation(program,key);
  const ridge=gl.getUniformLocation(program,'ridge');
  const software=softwareMotion(gl);
  const pos=gl.getAttribLocation(program,'position'), normal=gl.getAttribLocation(program,'normal');
  parts.forEach((p,i)=>upload(gl,p,i,software));
  if(comparison) uploadPrevious(gl);
  const roomPass=mount?roomRenderer(gl,software):null;
  let cold=software;
  $('model').textContent='';

  return function render(pick,x,y,setPin=true,capture=null) {
    const w=canvas.clientWidth, h=canvas.clientHeight;
    const moving=mounting && (playing || rotating || (pull && !pull.paused) || (fingers.size && !clickStart));
    const fast=moving && software && !pick;
    const dpr=moving && !software && lateFrames>=2 && !pick ? .55 : Math.min(devicePixelRatio||1,2);
    if(w===0 || h===0) return;
    const width=Math.round(w*dpr), height=Math.round(h*dpr);

    const right=[Math.cos(yaw),0,-Math.sin(yaw)];
    const eye=[Math.sin(yaw)*Math.cos(pitch),Math.sin(pitch),Math.cos(yaw)*Math.cos(pitch)];
    const up=cross(eye,right), axes=[right,up,eye];
    const {mid,scale,dz}=mounting?mountFrame(axes,w,h):inspectionFrame(axes,w,h);
    mid[0]-=panX/scale;
    mid[1]+=panY/scale;
    const origin=zero.map((_,k)=>right[k]*mid[0]+up[k]*mid[1]+eye[k]*mid[2]);
    const camera={origin,eye,basis:zero.flatMap((_,i)=>axes.map(axis=>axis[i])),
      scale:[scale*2/w,scale*2/h,-1.8/Math.max(dz,1e-10)]};
    // The handler follows the clock, but the released part can move at a
    // fixed clock value. Share its actual pose across both cache keys.
    // The person has finished walking at 8 s. Zooming in after that point
    // only changes the camera, so reuse the last actor mesh and shadow map.
    const actorTime=mount?.ridge?Math.min(8,seconds):0;
    camera.pose=mounting?[actorTime,payload.moved,payload.tilt||0].join(','):time;
    const project=p=>[w/2+(dot(p,right)-mid[0])*scale,h/2-(dot(p,up)-mid[1])*scale];
    if(fast) {
      cold=false;
      roomPass.motion(camera,axes,scale,w,h);
      return placeAction(project);
    }
    if(canvas.width!==width || canvas.height!==height) {
      canvas.width=width;
      canvas.height=height;
    }
    if(!pick && (overlay.width!==width || overlay.height!==height)) {
      overlay.width=width;
      overlay.height=height;
    }
    gl.viewport(0,0,width,height);
    if(mounting) roomPass(camera,'prepare');
    function drawParts(picking) {
      gl.clear(gl.COLOR_BUFFER_BIT|gl.DEPTH_BUFFER_BIT);
      if(mounting && !picking) roomPass(camera,'background');
      gl.useProgram(program);
      gl.enableVertexAttribArray(pos);
      gl.enableVertexAttribArray(normal);
      gl.uniformMatrix3fv(uniforms.basis,false,camera.basis);
      gl.uniform3fv(uniforms.scale,camera.scale);
      gl.uniform1i(uniforms.pick,picking?1:0);
      function drawGroup(group) {
        for(const p of group) {
          if(!guideVisible(p)) continue;
          gl.bindBuffer(gl.ARRAY_BUFFER,p.buffer);
          gl.vertexAttribPointer(pos,3,gl.FLOAT,false,24,0);
          gl.vertexAttribPointer(normal,3,gl.FLOAT,false,24,12);
          gl.uniform3fv(uniforms.center,sub(p.moved,origin));
          setPartTilt(gl,uniforms.tilt,p.tilt);
          const decorated=mounting || station==='build' || station==='guide';
          gl.uniform1i(ridge,decorated && mount?.ridge && p===payload?1:0);
          gl.uniform3fv(uniforms.color,picking?p.pick:comparing?p.savedRGB:p.rgb);
          gl.uniform1f(uniforms.highlight,presenting?0:focusPart===p?1:selected?-1:0);
          gl.drawArrays(gl.TRIANGLES,0,p.length);
        }
      }
      if(comparing) drawSplit(gl,width,height,drawGroup);
      else drawGroup(parts);
      if(mounting) roomPass(camera,picking?'mask':'person');
    }
    const outline=presenting && (hoverPart||(comparing?compared:selected));
    if(pick||outline) {
      // A hover or selection change alone can reuse the previous depth pass.
      const key=[w,h,station,placement?.shift,rowEdit?.moves && parts.map(p=>rowEdit.moves.get(p)),comparisonKey(),checking && isolated?selected.name:'',guideIndex,mounting,camera.pose,origin,camera.basis,camera.scale].join(',');
      ids.refresh(width,height,key,drawParts);
      if(pick) {
        const hit=ids.at(x/w,y/h);
        if(setPin==='probe') return surfaceProbe(hit,axes,mid,scale,w,h,x,y,snapEnabled);
        if(hit.part && setPin && !checking && !comparing) pinHit(hit,origin,axes,[w/scale,h/scale,dz/.9]);
        return hit.part;
      }
    }
    drawParts(false);
    if(capture) capture(project,dpr);
    if(outline) ids.trace(outline,dpr);
    ctx.setTransform(dpr,0,0,dpr,0,0);
    ctx.clearRect(0,0,w,h);
    if(cold && mounting) {
      // Prepare the first pose while the initial full-quality draw is in
      // flight. The first button press should not pay for allocation and JIT.
      cold=false;
      gl.flush();
      roomPass.motion(camera,axes,scale,w,h,true);
    }
    if(station==='build') showCompass(axes);
    if(measuring) drawDimension(project,w,h);
    if(checking) drawCheck(project,w,h);
    if(station==='guide') return drawGuide(project);
    if(presenting) return placeAction(project);
    if(paths) {
      ctx.setLineDash([4,5]);
      for(const p of parts) if(p.move && (!selected || selected===p)) {
        const a=project(p.center), b=project(p.moved);
        if(Math.hypot(...sub(a,b))<5) continue;
        ctx.lineWidth=p===focusPart?2:1.3;
        ctx.strokeStyle=p===focusPart?'#b06304':'#0d655bbb';
        ctx.beginPath();
        ctx.moveTo(...a);
        ctx.lineTo(...b);
        ctx.stroke();
      }
      ctx.setLineDash([]);
    }
    // A compact orientation triad and a live metric reference bar.
    ctx.font='bold 11px monospace';
    ctx.textAlign='center';
    ctx.textBaseline='middle';
    for(let k=0;k<3;k++) {
      const x=right[k], y=-up[k], ox=47, oy=h-47;
      if(Math.hypot(x,y)<.18) continue;
      ctx.strokeStyle=ctx.fillStyle=['#b4412e','#007258','#3669b1'][k];
      ctx.lineWidth=2;
      ctx.beginPath();
      ctx.moveTo(ox,oy);
      ctx.lineTo(ox+x*23,oy+y*23);
      ctx.stroke();
      ctx.fillText('XYZ'[k],ox+x*34,oy+y*34);
    }
    const unit=Math.pow(10,Math.floor(Math.log10(94/scale)));
    const bar=[5,2,1].find(v=>v*unit*scale<=94)*unit;
    const edge=w-21, base=h-24;
    ctx.strokeStyle=ctx.fillStyle='#415f62';
    ctx.lineWidth=1.5;
    ctx.beginPath();
    ctx.moveTo(edge-bar*scale,base-5);
    ctx.lineTo(edge-bar*scale,base);
    ctx.lineTo(edge,base);
    ctx.lineTo(edge,base-5);
    ctx.stroke();
    ctx.fillText(mm(bar),edge-Math.max(26,bar*scale/2),base-16);
  };
}
