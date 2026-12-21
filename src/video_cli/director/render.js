// A single context renders the main viewport, cut thumbnails and part IDs.
function createRenderer(canvas, scene, geometry) {
  const gl = canvas.getContext('webgl2',{antialias:true, preserveDrawingBuffer:true});
  if (!gl) throw Error('WebGL 2 is unavailable. Open in a browser with hardware acceleration enabled.');
  const program = gl.createProgram();
  function shader(type, source) {
    const s = gl.createShader(type);
    gl.shaderSource(s,source);
    gl.compileShader(s);
    if (!gl.getShaderParameter(s,gl.COMPILE_STATUS)) throw Error(gl.getShaderInfoLog(s));
    gl.attachShader(program,s);
  }
  shader(gl.VERTEX_SHADER,`#version 300 es
    layout(location=0) in vec3 point;
    layout(location=1) in vec3 normal;
    layout(location=2) in vec4 rgba;
    layout(location=3) in vec2 finish;
    uniform mat3 model, axes;
    uniform vec3 offset, focus, scale;
    out vec3 n, position;
    out vec4 color;
    out vec2 mr;
    void main() {
      vec3 pos = model * point + offset - focus;
      position = pos * axes;
      gl_Position = vec4(position * scale, 1.);
      n = (transpose(inverse(model)) * normal) * axes;
      color = rgba;
      mr = finish;
    }`);
  shader(gl.FRAGMENT_SHADER,`#version 300 es
    precision highp float;
    in vec3 n, position;
    in vec4 color;
    in vec2 mr;
    uniform vec3 pick;
    uniform float accent;
    out vec4 pixel;
    void main() {
      if (color.a < .02) discard;
      if (pick.z > .5) { pixel = vec4(pick,1.); return; }
      vec3 face = cross(dFdx(position), dFdy(position));
      vec3 N = normalize(dot(n,n) > 1e-16 ? n : face);
      if (N.z < 0.) N = -N;
      float metal = mr.x, gloss = 1.-mr.y;
      vec3 key = normalize(vec3(-.6,.9,.8));
      vec3 fill = normalize(vec3(.9,.4,.2));
      vec3 eye = vec3(0,0,1);
      float rim = pow(max(0.,1.-N.z),3.);
      float light = .55 + .49*max(0.,dot(N,key)) + .22*max(0.,dot(N,fill));
      vec3 R = reflect(-eye,N);
      float highlight = pow(max(dot(normalize(key+eye),N),0.), 10.+120.*gloss);
      float strip = pow(max(0.,1.-abs(R.y-.68)),12.) + .5*pow(max(0.,-R.x),12.);
      vec3 shine = mix(vec3(1.),color.rgb,metal*.7) *
        (highlight*(.09+.38*gloss) + strip*(.05+.48*gloss*metal));
      vec3 base = color.rgb * light + vec3(.63,.81,1.)*(.025+rim*.22);
      pixel = vec4(mix(base + shine,vec3(1.,.55,.24),accent),1.);
    }`);
  gl.linkProgram(program);
  if (!gl.getProgramParameter(program, gl.LINK_STATUS)) throw Error(gl.getProgramInfoLog(program));
  gl.useProgram(program);
  gl.enable(gl.DEPTH_TEST);
  gl.disable(gl.DITHER);
  function upload(target, data) {
    gl.bindBuffer(target, gl.createBuffer());
    gl.bufferData(target,data,gl.STATIC_DRAW);
  }
  upload(gl.ARRAY_BUFFER,geometry.vertices);
  upload(gl.ELEMENT_ARRAY_BUFFER,geometry.indices);
  [[3,0],[3,12],[4,24],[2,28]].forEach(([count,offset],i) => {
    gl.enableVertexAttribArray(i);
    gl.vertexAttribPointer(i,count,i<2 ? gl.FLOAT : gl.UNSIGNED_BYTE,i>=2,32,offset);
  });
  const loc = Object.fromEntries(['axes','focus','scale','model','offset','pick','accent']
    .map(k => [k,gl.getUniformLocation(program,k)]));
  // A one-pixel, single-sample target avoids blending IDs at triangle edges.
  const target = gl.createFramebuffer();
  gl.bindFramebuffer(gl.FRAMEBUFFER,target);
  for (const [format,point] of [[gl.RGBA8,gl.COLOR_ATTACHMENT0],[gl.DEPTH_COMPONENT24,gl.DEPTH_ATTACHMENT]]) {
    const buffer = gl.createRenderbuffer();
    gl.bindRenderbuffer(gl.RENDERBUFFER,buffer);
    gl.renderbufferStorage(gl.RENDERBUFFER,format,1,1);
    gl.framebufferRenderbuffer(gl.FRAMEBUFFER,point,gl.RENDERBUFFER,buffer);
  }
  gl.bindFramebuffer(gl.FRAMEBUFFER,null);
  function draw({view,frame,aspect,highlight}, thumbnail, hit) {
    const {right, up, toward, width, focus} = view;
    const w = thumbnail?.width ?? canvas.width, h = thumbnail?.height ?? canvas.height;
    if (hit) gl.bindFramebuffer(gl.FRAMEBUFFER,target);
    gl.viewport(hit ? -Math.floor(hit.x*w) : 0,hit ? -Math.floor((1-hit.y)*h) : 0,w,h);
    gl.clear(gl.COLOR_BUFFER_BIT | gl.DEPTH_BUFFER_BIT);
    gl.uniformMatrix3fv(loc.axes,false,[...right,...up,...toward]);
    gl.uniform3fv(loc.focus,focus);
    gl.uniform3f(loc.scale,2/width,2*aspect/width,-1/geometry.depth(view,frame));
    gl.uniform3f(loc.pick,0,0,0);
    scene.parts.forEach((part,i) => {
      const m = geometry.pose(part,frame);
      gl.uniformMatrix3fv(loc.model,false,m,0,9);
      gl.uniform3fv(loc.offset,m,9,3);
      if (highlight) gl.uniform1f(loc.accent,highlight(part));
      if (hit) gl.uniform3f(loc.pick,((i+1)&255)/255,((i+1)>>8)/255,1);
      gl.drawElements(gl.TRIANGLES,part.count,gl.UNSIGNED_INT,4*part.start);
    });
    if (highlight) gl.uniform1f(loc.accent,0);
    if (hit) {
      const id = new Uint8Array(4);
      gl.readPixels(0,0,1,1,gl.RGBA,gl.UNSIGNED_BYTE,id);
      gl.bindFramebuffer(gl.FRAMEBUFFER,null);
      return scene.parts[id[0]+id[1]*256-1];
    }
    if (thumbnail) {
      const ctx = thumbnail.getContext('2d');
      ctx.clearRect(0,0,w,h);
      ctx.drawImage(canvas,0,canvas.height-h,w,h,0,0,w,h);
    }
  }
  return draw;
}
