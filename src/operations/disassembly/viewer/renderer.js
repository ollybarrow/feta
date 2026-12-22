// Upload one static, flat-shaded vertex stream per part. Only transforms and
// selection uniforms change during playback, including the picking pass.
const dot=(a,b)=>a[0]*b[0]+a[1]*b[1]+a[2]*b[2];
const sub=(a,b)=>a.map((v,k)=>v-b[k]);
const abs=a=>a.map(Math.abs);
const cross=(a,b)=>[a[1]*b[2]-a[2]*b[1],a[2]*b[0]-a[0]*b[2],a[0]*b[1]-a[1]*b[0]];
function upload(gl,p,id) {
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
  const program=linkProgram(gl,`
    attribute vec3 position, normal;
    uniform mat3 basis;
    uniform vec3 center, scale;
    varying mediump vec3 n;
    void main() {
      n = basis * normal;
      gl_Position = vec4((basis * (position + center)) * scale,1.);
    }
  `,`
    #ifdef GL_FRAGMENT_PRECISION_HIGH
      precision highp float;
    #else
      precision mediump float;
    #endif
    uniform vec3 color;
    uniform float highlight;
    uniform bool pick;
    varying mediump vec3 n;
    void main() {
      if (pick) {
        // At most 120 parts. Store the ID in red and depth in green and blue.
        float z = gl_FragCoord.z*255.;
        gl_FragColor = vec4(color.r,floor(z)/255.,fract(z),1.);
        return;
      }
      vec3 N = normalize(n);
      if (N.z < 0.) N = -N;
      float light = .62 + .34 * max(0.,dot(N,normalize(vec3(-.55,.88,.52)))) + .16*N.y;
      float sheen = .16*pow(max(0.,dot(N,normalize(vec3(-.28,.45,.82)))),18.);
      float rim = pow(1. - max(0.,N.z),3.);
      vec3 rgb = color*light + vec3(.06,.09,.12)*(1.-light) + sheen + rim*.12;
      if(highlight>0.) rgb = mix(rgb,vec3(1.,.62,.13)*light,.72)+.08;
      if(highlight<0.) rgb = mix(rgb,vec3(.78,.85,.85),.54);
      gl_FragColor = vec4(rgb,1.);
    }
  `);
  gl.enable(gl.DEPTH_TEST);
  gl.disable(gl.DITHER);
  const uniforms={};
  for(const key of ['basis','center','scale','color','highlight','pick'])
    uniforms[key]=gl.getUniformLocation(program,key);
  const pos=gl.getAttribLocation(program,'position'), normal=gl.getAttribLocation(program,'normal');
  parts.forEach((p,i)=>upload(gl,p,i));
  $('model').textContent='';

  return function render(pick,x,y,setPin=true) {
    const w=canvas.clientWidth, h=canvas.clientHeight, dpr=Math.min(devicePixelRatio||1,2);
    if(w===0 || h===0) return;
    const width=Math.round(w*dpr), height=Math.round(h*dpr);
    if(canvas.width!==width || canvas.height!==height) {
      canvas.width=overlay.width=width;
      canvas.height=overlay.height=height;
    }
    gl.viewport(0,0,width,height);
    const right=[Math.cos(yaw),0,-Math.sin(yaw)];
    const eye=[Math.sin(yaw)*Math.cos(pitch),Math.sin(pitch),Math.cos(yaw)*Math.cos(pitch)];
    const up=cross(eye,right), axes=[right,up,eye];
    const low=[Infinity,Infinity,Infinity], high=low.map(v=>-v);
    const spans=axes.map(abs);
    for(const p of parts) {
      const f=clamp(time-(p.order??count),0,1), blend=f*f*(3-2*f);
      p.moved=p.move?.map((v,k)=>p.center[k]+v*blend) || p.center;
      for(let k=0;k<3;k++) {
        // Frame the complete travel once per camera angle. Fixed parts stay
        // put on screen while a moving part crosses the previous bounds.
        const start=dot(p.center,axes[k]), end=start+dot(p.move||zero,axes[k]);
        const half=dot(p.half,spans[k]);
        low[k]=Math.min(low[k],Math.min(start,end)-half);
        high[k]=Math.max(high[k],Math.max(start,end)+half);
      }
    }
    const mid=low.map((v,k)=>(v+high[k])/2);
    const [dx,dy,dz]=sub(high,low);
    const roomW=w*(presenting ? .71 : .82), roomH=Math.max(1,h-(presenting?144:96));
    const scale=zoom*Math.min(roomW/Math.max(dx,1e-10),roomH/Math.max(dy,1e-10));
    mid[0]-=panX/scale;
    mid[1]+=panY/scale;
    const origin=zero.map((_,k)=>right[k]*mid[0]+up[k]*mid[1]+eye[k]*mid[2]);
    gl.useProgram(program);
    gl.enableVertexAttribArray(pos);
    gl.enableVertexAttribArray(normal);
    gl.uniformMatrix3fv(uniforms.basis,false,zero.flatMap((_,i)=>axes.map(axis=>axis[i])));
    gl.uniform3f(uniforms.scale,scale*2/w,scale*2/h,-1.8/Math.max(dz,1e-10));
    function drawParts(picking) {
      gl.clear(gl.COLOR_BUFFER_BIT|gl.DEPTH_BUFFER_BIT);
      gl.uniform1i(uniforms.pick,picking?1:0);
      for(const p of parts) {
        gl.bindBuffer(gl.ARRAY_BUFFER,p.buffer);
        gl.vertexAttribPointer(pos,3,gl.FLOAT,false,24,0);
        gl.vertexAttribPointer(normal,3,gl.FLOAT,false,24,12);
        gl.uniform3fv(uniforms.center,sub(p.moved,origin));
        gl.uniform3fv(uniforms.color,picking?p.pick:p.rgb);
        gl.uniform1f(uniforms.highlight,presenting?0:focusPart===p?1:selected?-1:0);
        gl.drawArrays(gl.TRIANGLES,0,p.length);
      }
    }
    const outline=presenting && (hoverPart||selected);
    if(pick||outline) {
      // A hover or selection change alone can reuse the previous depth pass.
      const key=[w,h,presenting,time,yaw,pitch,zoom,panX,panY].join(',');
      ids.refresh(width,height,key,drawParts);
      if(pick) {
        const hit=ids.at(x/w,y/h);
        if(hit.part && setPin) pinHit(hit,origin,axes,[w/scale,h/scale,dz/.9]);
        return hit.part;
      }
    }
    drawParts(false);
    if(outline) ids.trace(outline,dpr);
    const project=p=>[w/2+(dot(p,right)-mid[0])*scale,h/2-(dot(p,up)-mid[1])*scale];
    ctx.setTransform(dpr,0,0,dpr,0,0);
    ctx.clearRect(0,0,w,h);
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
