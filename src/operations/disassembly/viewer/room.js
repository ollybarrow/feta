// An independent WebGL pass. No room, person, light or shadow enters the
// model, its ID buffer, or the saved geometry.
function roomRenderer(gl,software) {
  const {room,ridge}=mount, {x,floor,wall,size}=room;
  const base=[x,floor,wall], edge=512;
  const lit=linkProgram(gl,stageVertex,stageFragment);
  const depth=linkProgram(gl,`
    attribute vec3 vertex;
    uniform vec3 base, offset;
    uniform float unit;
    varying mediump float height;
    ${lightFrame}
    ${partRotation}
    void main() {
      vec3 p=(rotatePart(vertex)+offset-base)/unit;
      height=p.z/6.;
      gl_Position=vec4(lightUV(p)*2.-1.,1.-2.*height,1.);
    }
  `,`
    precision mediump float;
    varying mediump float height;
    void main(){gl_FragColor=vec4(height,0.,0.,1.);}
  `);
  const uniforms=(program,names)=>Object.fromEntries(names.split(' ').map(k=>[k,gl.getUniformLocation(program,k)]));
  const loc=uniforms(lit,'origin scale roomOrigin basis unit outline kind eye');
  const light=uniforms(depth,'base offset unit tilt');
  const vertex=gl.getAttribLocation(depth,'vertex');
  const attributes=['vertex','normal','tint'].map(k=>gl.getAttribLocation(lit,k));
  const texture=gl.createTexture(), target=gl.createFramebuffer(), z=gl.createRenderbuffer();
  gl.bindTexture(gl.TEXTURE_2D,texture);
  gl.texImage2D(gl.TEXTURE_2D,0,gl.RGBA,edge,edge,0,gl.RGBA,gl.UNSIGNED_BYTE,null);
  gl.texParameteri(gl.TEXTURE_2D,gl.TEXTURE_MIN_FILTER,gl.LINEAR_MIPMAP_LINEAR);
  gl.texParameteri(gl.TEXTURE_2D,gl.TEXTURE_WRAP_S,gl.CLAMP_TO_EDGE);
  gl.texParameteri(gl.TEXTURE_2D,gl.TEXTURE_WRAP_T,gl.CLAMP_TO_EDGE);
  gl.bindRenderbuffer(gl.RENDERBUFFER,z);
  gl.renderbufferStorage(gl.RENDERBUFFER,gl.DEPTH_COMPONENT16,edge,edge);
  gl.bindFramebuffer(gl.FRAMEBUFFER,target);
  gl.framebufferTexture2D(gl.FRAMEBUFFER,gl.COLOR_ATTACHMENT0,gl.TEXTURE_2D,texture,0);
  gl.framebufferRenderbuffer(gl.FRAMEBUFFER,gl.DEPTH_ATTACHMENT,gl.RENDERBUFFER,z);
  gl.bindFramebuffer(gl.FRAMEBUFFER,null);
  const roomBox=roomMesh(), furniture=roomMesh(), human=roomMesh();
  roomBox.box([x,floor+1.5*size,wall+2.5*size],[6*size,3*size,5*size],'#fff');
  // Continue the parquet past the cutaway walls when following a landing.
  // Only the downward-facing triangles of the room shell are floor.
  if(mount.drop) {
    const vertices=roomBox.data;
    for(let i=0;i<vertices.length;i+=9) {
      if(vertices[i+4]!==-1) continue;
      vertices[i]=x+Math.sign(vertices[i]-x)*10*size;
      vertices[i+2]=wall+Math.sign(vertices[i+2]-wall-2.5*size)*10*size;
    }
  }
  furnishRoom(furniture,room);
  function uploadProp(mesh) {
    mesh.buffer??=gl.createBuffer();
    gl.bindBuffer(gl.ARRAY_BUFFER,mesh.buffer);
    gl.bufferData(gl.ARRAY_BUFFER,new Float32Array(mesh.data),mesh===human?gl.DYNAMIC_DRAW:gl.STATIC_DRAW);
    mesh.length=mesh.data.length/9;
  }
  uploadProp(roomBox);
  uploadProp(furniture);
  const localProps=roomMesh();
  for(let i=0;i<furniture.data.length;i+=27) {
    if(furniture.data[i+2]-wall<size) localProps.data.push(...furniture.data.slice(i,i+27));
  }
  uploadProp(localProps);
  let stamp,actor;
  function relight(key) {
    if(stamp===key) return;
    stamp=key;
    if(ridge && actor!==seconds) {
      actor=seconds;
      drawHandler(human,room,payload.moved,seconds);
      uploadProp(human);
    }
    gl.bindTexture(gl.TEXTURE_2D,null);
    gl.bindFramebuffer(gl.FRAMEBUFFER,target);
    gl.viewport(0,0,edge,edge);
    gl.clear(gl.COLOR_BUFFER_BIT|gl.DEPTH_BUFFER_BIT);
    gl.useProgram(depth);
    gl.uniform3fv(light.base,base);
    gl.uniform1f(light.unit,size);
    gl.enableVertexAttribArray(vertex);
    function cast(mesh,offset,stride) {
      gl.uniform3fv(light.offset,offset);
      setPartTilt(gl,light.tilt,mesh.tilt);
      gl.bindBuffer(gl.ARRAY_BUFFER,mesh.buffer);
      gl.vertexAttribPointer(vertex,3,gl.FLOAT,false,stride,0);
      gl.drawArrays(gl.TRIANGLES,0,mesh.length);
    }
    // The window bays are on the far walls, outside this local light pass.
    cast(localProps,zero,36);
    for(const p of parts) cast(p,p.moved,24);
    if(ridge) cast(human,zero,36);
    gl.disableVertexAttribArray(vertex);
    gl.bindFramebuffer(gl.FRAMEBUFFER,null);
    gl.bindTexture(gl.TEXTURE_2D,texture);
    gl.generateMipmap(gl.TEXTURE_2D);
    gl.viewport(0,0,canvas.width,canvas.height);
  }
  function render(mesh,kind,stroke=0) {
    gl.uniform1i(loc.kind,kind);
    gl.uniform1f(loc.outline,stroke);
    gl.bindBuffer(gl.ARRAY_BUFFER,mesh.buffer);
    attributes.forEach((id,i)=>{
      gl.enableVertexAttribArray(id);
      gl.vertexAttribPointer(id,3,gl.FLOAT,false,36,12*i);
    });
    gl.drawArrays(gl.TRIANGLES,0,mesh.length);
    for(const id of attributes) gl.disableVertexAttribArray(id);
  }
  function setup({origin,scale,basis,eye}) {
    gl.useProgram(lit);
    gl.uniform3fv(loc.roomOrigin,base);
    gl.uniform3fv(loc.origin,origin);
    gl.uniform1f(loc.unit,size);
    gl.uniform3fv(loc.eye,eye);
    gl.uniform3fv(loc.scale,scale);
    gl.uniformMatrix3fv(loc.basis,false,basis);
    gl.enable(gl.CULL_FACE);
  }
  function paintRoom(camera,pass) {
    if(pass==='prepare') return relight(camera.pose);
    if(pass==='background') {
      setup(camera);
      gl.bindTexture(gl.TEXTURE_2D,texture);
      gl.cullFace(gl.FRONT);
      render(roomBox,0);
      gl.cullFace(gl.BACK);
      render(furniture,1);
      gl.clear(gl.DEPTH_BUFFER_BIT);
    } else if(ridge) {
      setup(camera);
      // Never sample an attached ID texture during a picking pass.
      gl.bindTexture(gl.TEXTURE_2D,texture);
      if(pass==='person') {
        gl.cullFace(gl.FRONT);
        render(human,2,.0045);
      }
      gl.cullFace(gl.BACK);
      render(human,pass==='person'?2:3);
    }
    gl.disable(gl.CULL_FACE);
  }
  if(software) paintRoom.motion=motionRenderer(furniture,localProps);
  return paintRoom;
}
