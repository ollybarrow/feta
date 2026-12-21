// A separate depth buffer draws the nearest face of the union exactly once.
// The overlay stays visible even behind a wall, without stacking opacity
// where neighbouring blocks meet. Coordinates start at the grid minimum.
function createShell(canvas,blocks,report) {
  const gl=canvas.getContext('webgl2',{antialias:true,preserveDrawingBuffer:true});
  if (!gl) throw Error('The envelope requires WebGL 2.');
  const {min,max,cell}=report;
  const vertices=[];
  for (const bounds of blocks) {
    const local=bounds.map(p => p.map((n,i) => n-min[i]));
    for (let i=0;i<3;i++) {
      for (let side=0;side<=1;side++) {
        for (const corner of [0,1,3,0,3,2]) {
          const p=[];
          p[i]=local[side][i];
          p[(i+1)%3]=local[corner&1][(i+1)%3];
          p[(i+2)%3]=local[corner>>1][(i+2)%3];
          vertices.push(...p,i,local[0][1]);
        }
      }
    }
  }
  const program=gl.createProgram();
  function shader(type,source) {
    const s=gl.createShader(type);
    gl.shaderSource(s,source);
    gl.compileShader(s);
    if (!gl.getShaderParameter(s,gl.COMPILE_STATUS)) throw Error(gl.getShaderInfoLog(s));
    gl.attachShader(program,s);
  }
  shader(gl.VERTEX_SHADER,`#version 300 es
    layout(location=0) in vec3 point;
    layout(location=1) in float axis;
    layout(location=2) in float low;
    uniform mat3 axes;
    uniform vec3 scale,focus;
    uniform float cap,cell;
    out vec2 grid;
    flat out float shade;
    void main() {
      // Lower the whole top face of a clipped box to keep the section closed.
      vec3 p=vec3(point.x,min(point.y,cap),point.z);
      gl_Position=low>=cap ? vec4(0.,0.,2.,1.) : vec4(((p-focus)*axes)*scale,1.);
      grid=(axis==0. ? p.zy : axis==1. ? p.xz : p.xy)/cell;
      shade=axis==0. ? .35 : axis==2. ? .58 : point.y>cap ? 1. : .83;
    }`);
  shader(gl.FRAGMENT_SHADER,`#version 300 es
    precision highp float;
    in vec2 grid;
    flat in float shade;
    uniform float opacity;
    out vec4 pixel;
    void main() {
      vec2 fw=max(fwidth(grid),vec2(.00001));
      vec2 borders=(1.-smoothstep(vec2(0.),fw*.9,abs(fract(grid+.5)-.5)))
                    *(1.-smoothstep(vec2(.12),vec2(.25),fw));
      float line=max(borders.x,borders.y);
      vec3 color=mix(vec3(.85,.32,.066),vec3(1.,.71,.18),shade);
      color=mix(color,vec3(1.,.93,.75),line*.62);
      float alpha=min(1.,opacity+.26*line);
      pixel=vec4(color*alpha,alpha);
    }`);
  gl.linkProgram(program);
  if (!gl.getProgramParameter(program,gl.LINK_STATUS)) throw Error(gl.getProgramInfoLog(program));
  gl.useProgram(program);
  gl.enable(gl.DEPTH_TEST);
  gl.bindBuffer(gl.ARRAY_BUFFER,gl.createBuffer());
  gl.bufferData(gl.ARRAY_BUFFER,new Float32Array(vertices),gl.STATIC_DRAW);
  [3,1,1].forEach((size,i) => {
    gl.enableVertexAttribArray(i);
    gl.vertexAttribPointer(i,size,gl.FLOAT,false,20,[0,12,16][i]);
  });
  const uniform=k => gl.getUniformLocation(program,k);
  gl.uniform1f(uniform('cell'),cell);
  return (view,layers,overlay) => {
    gl.viewport(0,0,canvas.width,canvas.height);
    gl.clear(gl.COLOR_BUFFER_BIT|gl.DEPTH_BUFFER_BIT);
    const {right,up,toward,width,focus}=view;
    const depth=focus.reduce((n,p,i) => n+Math.max(Math.abs(max[i]-p),Math.abs(min[i]-p)),cell);
    gl.uniformMatrix3fv(uniform('axes'),false,[...right,...up,...toward]);
    gl.uniform3fv(uniform('focus'),focus.map((n,i) => n-min[i]));
    gl.uniform3f(uniform('scale'),2/width,2*canvas.width/canvas.height/width,-1/depth);
    gl.uniform1f(uniform('cap'),cell*layers);
    gl.uniform1f(uniform('opacity'),overlay ? .36 : 1);
    gl.drawArrays(gl.TRIANGLES,0,vertices.length/5);
  };
}
