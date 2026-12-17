// The 3D viewer shares the original vertex/index arrays with the section
// viewer and allocates GPU buffers only when the user selects it.
const orbit=el('orbit');
function createRenderer() {
  const gl=orbit.getContext('webgl2',{alpha:false,antialias:true});
  if (!gl) throw Error('WebGL 2 unavailable');
  const program=gl.createProgram();
  function shader(type,source) {
    const s=gl.createShader(type);
    gl.shaderSource(s,source);gl.compileShader(s);
    if (!gl.getShaderParameter(s,gl.COMPILE_STATUS)) throw Error(gl.getShaderInfoLog(s));
    gl.attachShader(program,s);gl.deleteShader(s);
  }
  shader(gl.VERTEX_SHADER,`#version 300 es
    layout(location=0) in vec3 position;
    uniform vec3 origin,right,up,eye,scale;
    out vec3 world;
    void main() {
      world=position;
      vec3 p=position-origin;
      gl_Position=vec4(vec3(dot(p,right),dot(p,up),-dot(p,eye))*scale,1.);
    }`);
  shader(gl.FRAGMENT_SHADER,`#version 300 es
    precision highp float;
    in vec3 world;
    uniform vec3 color;
    uniform vec2 bed;
    uniform float threshold;
    uniform bool plate;
    out vec4 pixel;
    void main() {
      if (plate) {
        vec2 d=max(fwidth(world.xy),vec2(0.0001));
        vec2 cells=abs(fract(world.xy/10.+0.5)-0.5)*10./d;
        float grid=1.-smoothstep(0.,1.,min(cells.x,cells.y));
        vec2 margin=min(world.xy,bed-world.xy)/d;
        float frame=1.-smoothstep(0.5,2.,min(margin.x,margin.y));
        pixel=vec4(vec3(0.986,0.993,0.997)-0.12*grid-0.36*frame,1.);
      } else {
        vec3 n=normalize(cross(dFdx(world),dFdy(world)));
        if (!gl_FrontFacing) n=-n;
        float light=0.60+0.28*max(dot(n,normalize(vec3(-0.4,-0.6,0.9))),0.)
                    +0.18*max(n.z,0.)+0.08*max(n.x,0.);
        bool warning=world.z>0.0001 && n.z < -threshold;
        pixel=vec4(warning ? vec3(0.92,0.12,0.07) : color*light+0.025,1.);
      }
    }`);
  gl.linkProgram(program);
  if (!gl.getProgramParameter(program,gl.LINK_STATUS)) throw Error(gl.getProgramInfoLog(program));
  gl.useProgram(program);
  const u={};
  for (const name of ['origin','right','up','eye','scale','color','bed','threshold','plate'])
    u[name]=gl.getUniformLocation(program,name);
  function mesh(xyz,indices) {
    const vao=gl.createVertexArray();
    gl.bindVertexArray(vao);
    gl.bindBuffer(gl.ARRAY_BUFFER,gl.createBuffer());
    gl.bufferData(gl.ARRAY_BUFFER,xyz,gl.STATIC_DRAW);
    gl.enableVertexAttribArray(0);
    gl.vertexAttribPointer(0,3,gl.FLOAT,false,0,0);
    gl.bindBuffer(gl.ELEMENT_ARRAY_BUFFER,gl.createBuffer());
    gl.bufferData(gl.ELEMENT_ARRAY_BUFFER,indices,gl.STATIC_DRAW);
    return vao;
  }
  const [w,h]=bed;
  const plate=mesh(new Float32Array([0,0,0,w,0,0,w,h,0,0,h,0]),new Uint32Array([0,1,2,0,2,3]));
  for (const p of parts) {
    p.vao=mesh(p.xyz,p.faces);
    p.rgb=p.color.slice(1).match(/../g).map(c=>parseInt(c,16)/255);
  }
  if (gl.getError()!==gl.NO_ERROR) throw Error('3D memory unavailable');
  gl.clearColor(234/255,240/255,242/255,1);
  gl.uniform2f(u.bed,w,h);
  let yaw=.53,pitch=.64,multiplier=1,target='bed',start,frame;
  function paint() {
    frame=null;
    if (!orbiting) return;
    if (orbit.width!==canvas.width || orbit.height!==canvas.height) {
      orbit.width=canvas.width;orbit.height=canvas.height;
    }
    gl.viewport(0,0,orbit.width,orbit.height);
    gl.clear(gl.COLOR_BUFFER_BIT|gl.DEPTH_BUFFER_BIT);
    const [a,b,c,d]=[Math.cos(yaw),Math.sin(yaw),Math.cos(pitch),Math.sin(pitch)];
    const model=target==='model';
    const [x,y,z]=model?size:[w,h,max[2]];
    const span=Math.max(.001,Math.abs(a)*x+Math.abs(b)*y);
    const rise=Math.max(.001,Math.abs(b*d)*x+Math.abs(a*d)*y+c*z);
    const k=multiplier*Math.min((width-48)/span,(height-115)/rise)*1.8;
    gl.uniform3f(u.scale,k/width,k/height,.9/Math.hypot(...bed));
    gl.uniform3f(u.right,a,b,0);gl.uniform3f(u.up,-b*d,a*d,c);gl.uniform3f(u.eye,b*c,-a*c,d);
    gl.uniform3fv(u.origin,model?min.map((n,i)=>(n+max[i])/2):[w/2,h/2,z/2]);
    gl.uniform1f(u.threshold,el('overhang').checked?Math.sin(cfg.overhang*Math.PI/180):2);
    gl.disable(gl.DEPTH_TEST);
    gl.uniform1i(u.plate,1);
    gl.bindVertexArray(plate);gl.drawElements(gl.TRIANGLES,6,gl.UNSIGNED_INT,0);
    gl.enable(gl.DEPTH_TEST);
    gl.uniform1i(u.plate,0);
    for (const p of parts) if (p.check.checked) {
      gl.uniform3fv(u.color,p.rgb);gl.bindVertexArray(p.vao);
      gl.drawElements(gl.TRIANGLES,p.faces.length,gl.UNSIGNED_INT,0);
    }
    el('status').textContent=parts.some(p=>p.check.checked)?'':'All parts hidden';
    for (const id of ['bed','model']) el(id).setAttribute('aria-pressed',target===id && multiplier===1);
  }
  function draw() {if (!frame) frame=requestAnimationFrame(paint);}
  function turn(x,y) {yaw=x;pitch=Math.max(-1.56,Math.min(1.56,y));draw();}
  orbit.onpointerdown=e=>{
    orbit.setPointerCapture(e.pointerId);
    start={x:e.clientX,y:e.clientY,yaw,pitch};
  };
  orbit.onlostpointercapture=()=>{start=null};
  orbit.onpointermove=e=>{
    if (start) turn(start.yaw-(e.clientX-start.x)*.009,start.pitch+(e.clientY-start.y)*.009);
  };
  orbit.onkeydown=e=>{
    if (!['ArrowLeft','ArrowRight','ArrowUp','ArrowDown'].includes(e.key)) return;
    e.preventDefault();
    turn(yaw+.12*((e.key==='ArrowLeft')-(e.key==='ArrowRight')),
      pitch+.12*((e.key==='ArrowUp')-(e.key==='ArrowDown')));
  };
  orbit.onwheel=e=>{e.preventDefault();zoom(e.deltaY<0?1.18:1/1.18)};
  el('reset').onclick=()=>{target='bed';multiplier=1;turn(.53,.64)};
  el('overhang').onchange=draw;
  return {
    draw,
    fit(kind) {target=kind;multiplier=1;draw();},
    zoom(amount) {multiplier=Math.min(30,Math.max(.25,multiplier*amount));draw();}
  };
}
function set3d(active) {
  play(false);
  orbiting=active;
  document.body.classList.toggle('orbiting',active);
  el('orbitControls').hidden=!active;el('layerControls').hidden=active;
  el('layersMode').setAttribute('aria-pressed',!active);
  el('orbitMode').setAttribute('aria-pressed',active);
  draw();
}
function unavailable() {
  set3d(false);
  el('orbitMode').disabled=true;
  el('orbitMode').title='3D requires WebGL 2';
  el('status').textContent='3D unavailable. Layer preview remains available.';
}
el('threshold').textContent='Overhangs above '+fmt(cfg.overhang)+'°';
el('layersMode').onclick=()=>set3d(false);
el('orbitMode').onclick=()=>{
  try {
    if (!renderer) renderer=createRenderer();
    set3d(true);
  } catch { unavailable(); }
};
orbit.addEventListener('webglcontextlost',unavailable);

init();
