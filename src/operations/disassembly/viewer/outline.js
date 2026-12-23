// The solid pass and the picking pass share geometry, camera and depth test.
// Keep IDs in an unfiltered texture so adjacent parts never mix at a pixel.
function linkProgram(gl,vertex,fragment) {
  const program=gl.createProgram();
  for(const [type,source] of [[gl.VERTEX_SHADER,vertex],[gl.FRAGMENT_SHADER,fragment]]) {
    const stage=gl.createShader(type);
    gl.shaderSource(stage,source);
    gl.compileShader(stage);
    if(!gl.getShaderParameter(stage,gl.COMPILE_STATUS)) throw Error(gl.getShaderInfoLog(stage));
    gl.attachShader(program,stage);
    gl.deleteShader(stage);
  }
  gl.linkProgram(program);
  if(!gl.getProgramParameter(program,gl.LINK_STATUS)) throw Error(gl.getProgramInfoLog(program));
  return program;
}

function partIds(gl) {
  const target=gl.createFramebuffer(), depth=gl.createRenderbuffer(), ids=gl.createTexture();
  gl.bindTexture(gl.TEXTURE_2D,ids);
  gl.texParameteri(gl.TEXTURE_2D,gl.TEXTURE_MIN_FILTER,gl.NEAREST);
  gl.texParameteri(gl.TEXTURE_2D,gl.TEXTURE_MAG_FILTER,gl.NEAREST);
  gl.texParameteri(gl.TEXTURE_2D,gl.TEXTURE_WRAP_S,gl.CLAMP_TO_EDGE);
  gl.texParameteri(gl.TEXTURE_2D,gl.TEXTURE_WRAP_T,gl.CLAMP_TO_EDGE);
  const triangle=gl.createBuffer();
  gl.bindBuffer(gl.ARRAY_BUFFER,triangle);
  gl.bufferData(gl.ARRAY_BUFFER,new Float32Array([-1,-1,3,-1,-1,3]),gl.STATIC_DRAW);
  const program=linkProgram(gl,`
    attribute vec2 corner;
    void main() { gl_Position=vec4(corner,0.,1.); }
  `,`
    #ifdef GL_FRAGMENT_PRECISION_HIGH
      precision highp float;
    #else
      precision mediump float;
    #endif
    uniform sampler2D ids;
    uniform vec2 texel;
    uniform float chosen;
    uniform float radius;
    bool inside(vec2 delta) {
      float id=texture2D(ids,(gl_FragCoord.xy+delta)*texel).r;
      return abs(id-chosen)<.5/255.;
    }
    void main() {
      // Trace the inner silhouette only. Foreground occluders keep their color.
      if (!inside(vec2(0.))) discard;
      vec2 stepX=vec2(radius,0.);
      vec2 diagonal=vec2(radius*.707);
      if (inside(stepX) && inside(-stepX) && inside(stepX.yx) && inside(-stepX.yx) &&
          inside(diagonal) && inside(-diagonal) && inside(vec2(diagonal.x,-diagonal.y)) &&
          inside(vec2(-diagonal.x,diagonal.y))) discard;
      gl_FragColor=vec4(.1,.55,1.,1.);
    }
  `);
  const corner=gl.getAttribLocation(program,'corner');
  const texel=gl.getUniformLocation(program,'texel'), chosen=gl.getUniformLocation(program,'chosen');
  const radius=gl.getUniformLocation(program,'radius');
  let width=0,height=0,stamp;
  function refresh(w,h,key,draw) {
    if(width===w && height===h && stamp===key) return;
    gl.bindFramebuffer(gl.FRAMEBUFFER,target);
    if(width!==w || height!==h) {
      width=w;
      height=h;
      gl.bindTexture(gl.TEXTURE_2D,ids);
      gl.texImage2D(gl.TEXTURE_2D,0,gl.RGBA,w,h,0,gl.RGBA,gl.UNSIGNED_BYTE,null);
      gl.framebufferTexture2D(gl.FRAMEBUFFER,gl.COLOR_ATTACHMENT0,gl.TEXTURE_2D,ids,0);
      gl.bindRenderbuffer(gl.RENDERBUFFER,depth);
      gl.renderbufferStorage(gl.RENDERBUFFER,gl.DEPTH_COMPONENT16,w,h);
      gl.framebufferRenderbuffer(gl.FRAMEBUFFER,gl.DEPTH_ATTACHMENT,gl.RENDERBUFFER,depth);
      if(gl.checkFramebufferStatus(gl.FRAMEBUFFER)!==gl.FRAMEBUFFER_COMPLETE)
        throw Error('Selection buffer unavailable');
    }
    gl.bindTexture(gl.TEXTURE_2D,null);
    draw(true);
    gl.bindFramebuffer(gl.FRAMEBUFFER,null);
    stamp=key;
  }
  const pixel=new Uint8Array(4);
  function at(x,y) {
    const col=clamp(Math.floor(x*width),0,width-1);
    const row=clamp(Math.floor(y*height),0,height-1);
    gl.bindFramebuffer(gl.FRAMEBUFFER,target);
    gl.readPixels(col,height-1-row,1,1,gl.RGBA,gl.UNSIGNED_BYTE,pixel);
    gl.bindFramebuffer(gl.FRAMEBUFFER,null);
    const depth=(pixel[1]+pixel[2]/255)/255;
    return {part:pickables[pixel[0]-1]||null, u:(col+.5)/width, v:(row+.5)/height, depth};
  }
  function trace(part,dpr) {
    gl.disable(gl.DEPTH_TEST);
    gl.useProgram(program);
    gl.enableVertexAttribArray(corner);
    gl.bindBuffer(gl.ARRAY_BUFFER,triangle);
    gl.vertexAttribPointer(corner,2,gl.FLOAT,false,0,0);
    gl.bindTexture(gl.TEXTURE_2D,ids);
    gl.uniform2f(texel,1/width,1/height);
    gl.uniform1f(radius,Math.round(2*dpr));
    gl.uniform1f(chosen,part.pick[0]);
    gl.drawArrays(gl.TRIANGLES,0,3);
    gl.disableVertexAttribArray(corner);
    gl.enable(gl.DEPTH_TEST);
  }
  return {refresh,at,trace};
}

// Invert the orthographic transform at the pixel centre. The anchor follows the
// mesh through an explosion or reversal because it is stored in the rest pose.
function pinHit({part,u,v,depth},origin,axes,span) {
  const [right,up,eye]=axes;
  const x=(u-.5)*span[0], y=(.5-v)*span[1], z=(.5-depth)*span[2];
  const offset=origin.map((value,k)=>
    value+x*right[k]+y*up[k]+z*eye[k]-part.moved[k]);
  delete part.measurement;
  part.pin=turnX(offset,-(part.tilt||0)).map((v,k)=>v+part.center[k]);
}
