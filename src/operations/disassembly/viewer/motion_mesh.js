// Passes use a common camera basis, including the shear in the shadow map.
// Parts live in local coordinates. The room and rig are in world coordinates.
function motionMesh(frame,data,kind) {
  const {width,height,scale,axes:[r,u,e],origin}=frame;
  const shadow=!frame.color;
  const tag=kind==='actor'?255:0;
  const xyz=frame.vertex;
  const {x,wall,size}=mount.room;
  for(let i=0;i<data.length;i+=27) {
    if(kind==='decor' && !shadow) {
      const z=(data[i+2]-wall)/size;
      if((z<.65 && e[2]<0) || (z>4.6 && e[2]>0) || (data[i]<x-2.25*size && e[0]<0)) continue;
    }
    let ink=0;
    if(!shadow) {
      const nx=data[i+3],ny=data[i+4],nz=data[i+5];
      if(kind==='decor' && nx*e[0]+ny*e[1]+nz*e[2]<=0) continue;
      const light=-.39*nx+.81*ny+.44*nz;
      const k=kind==='decor' ? .88+.17*light : .91+.11*Math.max(0,light);
      ink=motionRgb(data[i+6]*k,data[i+7]*k,data[i+8]*k);
    }
    for(let j=i,v=0;v<9;j+=9,v+=3) {
      const px=data[j]-origin[0],py=data[j+1]-origin[1],pz=data[j+2]-origin[2];
      xyz[v]=frame.mx+scale*(px*r[0]+py*r[1]+pz*r[2]);
      xyz[v+1]=frame.my-scale*(px*u[0]+py*u[1]+pz*u[2]);
      xyz[v+2]=px*e[0]+py*e[1]+pz*e[2];
    }
    if((xyz[1]<0 && xyz[4]<0 && xyz[7]<0) ||
       (xyz[1]>=height && xyz[4]>=height && xyz[7]>=height) ||
       (xyz[0]<0 && xyz[3]<0 && xyz[6]<0) ||
       (xyz[0]>=width && xyz[3]>=width && xyz[6]>=width)) continue;
    motionTriangle(frame,xyz[0],xyz[1],xyz[2],xyz[3],xyz[4],xyz[5],xyz[6],xyz[7],xyz[8],ink,tag);
  }
}

function motionEdges(frame,selected) {
  const {color,ids,width,height}=frame, chosen=selected?.motionId;
  // All samples already have a visibility result, so a foreground arm
  // occludes a selected part without a GPU readback or an extra ID pass.
  for(let i=width,end=width*(height-1);i<end;i++) {
    const id=ids[i];
    if(!id || (id!==255 && id!==chosen)) continue;
    if((i%width!==width-1 && ids[i+1]!==id) || (i%width!==0 && ids[i-1]!==id) ||
       ids[i-width]!==id || ids[i+width]!==id)
      color[i]=id===255?0xff49403a:0xffff8c1a;
  }
}

// Index the original part coordinates. A strap vertex shared by six
// triangles needs only one projection per pass.
function motionGeometry(p,id) {
  const indices=new Uint32Array(p.indices.length);
  const compact=new Map();
  const vertices=[];
  for(let i=0;i<indices.length;i++) {
    const key=p.indices[i];
    if(!compact.has(key)) {
      compact.set(key,vertices.length);
      vertices.push(...sub(p.positions[key],p.center));
    }
    indices[i]=compact.get(key);
  }
  p.motionId=id+1;
  return {indices,xyz:new Float64Array(vertices),projected:new Float64Array(vertices.length)};
}

function motionPart(frame,part) {
  const {mx,my,scale,axes:[r,u,e],origin}=frame;
  const {indices,xyz,projected:q}=part.stream;
  const [ox,oy,oz]=sub(part.moved||part.center,origin);
  const s=Math.sin(part.tilt||0), c=Math.cos(part.tilt||0);
  for(let i=0;i<xyz.length;i+=3) {
    const x=xyz[i]+ox, y=c*xyz[i+1]-s*xyz[i+2]+oy, z=s*xyz[i+1]+c*xyz[i+2]+oz;
    q[i]=mx+scale*(x*r[0]+y*r[1]+z*r[2]);
    q[i+1]=my-scale*(x*u[0]+y*u[1]+z*u[2]);
    q[i+2]=x*e[0]+y*e[1]+z*e[2];
  }
  const artwork=part===payload && mount.ridge, base=part.rgb;
  for(let i=0;i<indices.length;i+=3) {
    const a=indices[i], b=indices[i+1], d=indices[i+2];
    const ax=q[a],bx=q[b],cx=q[d],ay=q[a+1],by=q[b+1],cy=q[d+1];
    // A subpixel triangle which covers no sample row or column is invisible.
    if(Math.ceil(Math.min(ay,by,cy))>=Math.max(ay,by,cy) ||
       Math.ceil(Math.min(ax,bx,cx))>=Math.max(ax,bx,cx)) continue;
    const az=q[a+2],bz=q[b+2],cz=q[d+2];
    let ink=0;
    if(frame.color) {
      // Cross the projected edges in the camera frame, undoing the Y flip.
      const nx=(cy-ay)*(bz-az)-(by-ay)*(cz-az);
      const ny=(cx-ax)*(bz-az)-(bx-ax)*(cz-az);
      const nz=((cx-ax)*(by-ay)-(bx-ax)*(cy-ay))/scale;
      const sign=(nz<0?-1:1)/Math.sqrt(nx*nx+ny*ny+nz*nz);
      const k=.62+.34*Math.max(0,sign*(-.47*nx+.75*ny+.44*nz))+.16*ny*sign;
      const spec=sign*(-.26*nx+.42*ny+.87*nz);
      const edge=1-nz*sign;
      const rim=(spec>.75 ? .16*spec**18 : 0)+.10*edge*edge*edge;
      ink=artwork?Math.min(255,204*(k+rim)):motionRgb(base[0]*k+rim,base[1]*k+rim,base[2]*k+rim);
    }
    motionTriangle(frame,ax,ay,az,bx,by,bz,cx,cy,cz,ink,part.motionId);
  }
}
