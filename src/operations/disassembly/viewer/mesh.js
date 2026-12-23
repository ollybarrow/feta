// Presentation props only. CCW front faces, world-space positions and normals,
// then sRGB colour. Reuse the same vertex array between poses.
function roomMesh(sides=10,bands=7) {
  const data=[];
  // Rewind instead of releasing the storage. Trim any trailing triangles
  // after the pose is complete in case a segment had zero length.
  let cursor=0;
  function reset() { cursor=0; }
  function finish() { data.length=cursor; }
  // Two rings of scratch vertices suffice for all the curved shapes.
  const ring=Array.from({length:sides},(_,i)=>{
    const angle=i*2*Math.PI/sides;
    return [Math.cos(angle),Math.sin(angle)];
  });
  const latitudes=Array.from({length:bands+1},(_,b)=>{
    const angle=Math.PI*(b/bands-.5);
    return [b && b<bands ? Math.cos(angle) : 0,Math.sin(angle)];
  });
  const points=Array.from({length:Math.max(8,2*sides)},()=>[0,0,0]);
  const normals=points.map(()=>[0,0,0]);
  const identity=[[1,0,0],[0,1,0],[0,0,1]];
  let red,green,blue,last;
  function paint(hex) {
    if(hex===last) return;
    last=hex;
    const digits=hex.slice(1);
    const rgb=parseInt(digits.length===3?digits.replace(/./g,'$&$&'):digits,16);
    red=(rgb>>16&255)/255;
    green=(rgb>>8&255)/255;
    blue=(rgb&255)/255;
  }
  function vertex(p,n) {
    const i=cursor;
    data[i]=p[0]; data[i+1]=p[1]; data[i+2]=p[2];
    data[i+3]=n[0]; data[i+4]=n[1]; data[i+5]=n[2];
    data[i+6]=red; data[i+7]=green; data[i+8]=blue;
    cursor+=9;
  }
  function flat(a,b,c,n) {
    vertex(a,n); vertex(b,n); vertex(c,n);
  }
  function smooth(i,j,k) {
    vertex(points[i],normals[i]);
    vertex(points[j],normals[j]);
    vertex(points[k],normals[k]);
  }
  function connect(low,high,hasLow,hasHigh) {
    for(let i=0;i<sides;i++) {
      const j=(i+1)%sides;
      if(hasLow) smooth(low+i,low+j,high+j);
      if(hasHigh) smooth(low+i,high+j,high+i);
    }
  }
  function difference(a,b) {
    return [a[0]-b[0],a[1]-b[1],a[2]-b[2]];
  }
  function product(a,b) {
    return [a[1]*b[2]-a[2]*b[1],a[2]*b[0]-a[0]*b[2],a[0]*b[1]-a[1]*b[0]];
  }
  function normalize(v) {
    const length=Math.hypot(v[0],v[1],v[2]);
    if(length) for(let k=0;k<3;k++) v[k]/=length;
    return length;
  }
  function opposite(v) {
    return [-v[0],-v[1],-v[2]];
  }
  function frame(w) {
    // Project world X onto the segment's normal plane unless nearly parallel.
    const v=product(w,identity[Math.abs(w[0])>.999?1:0]);
    normalize(v);
    return [product(v,w),v,w];
  }
  function tri(a,b,c,hex) {
    const n=product(difference(b,a),difference(c,a));
    if(!normalize(n)) return;
    paint(hex);
    flat(a,b,c,n);
    flat(c,b,a,opposite(n));
  }
  function axes([x,y,z]) {
    // Apply rotations about X, then Y, then Z.
    const cx=Math.cos(x), cy=Math.cos(y), cz=Math.cos(z);
    const sx=Math.sin(x), sy=Math.sin(y), sz=Math.sin(z);
    return [[cy*cz,cy*sz,-sy],
      [cz*sy*sx-sz*cx,sz*sy*sx+cz*cx,cy*sx],
      [cz*sy*cx+sz*sx,sz*sy*cx-cz*sx,cy*cx]];
  }
  function box(center,size,hex,rotation) {
    const basis=rotation?axes(rotation):identity;
    paint(hex);
    for(let i=0;i<8;i++) {
      for(let k=0;k<3;k++) {
        let x=center[k];
        for(let a=0;a<3;a++) x+=((i&(1<<a)) ? .5 : -.5)*size[a]*basis[a][k];
        points[i][k]=x;
      }
    }
    for(let a=0;a<3;a++) {
      const side=1<<a, u=1<<((a+1)%3), v=1<<((a+2)%3);
      const n=basis[a], back=opposite(n);
      flat(points[0],points[v],points[u+v],back);
      flat(points[0],points[u+v],points[u],back);
      flat(points[side],points[side+u],points[7],n);
      flat(points[side],points[7],points[side+v],n);
    }
  }
  function rod(start,end,r0,hex,r1=r0) {
    const w=difference(end,start), length=normalize(w);
    if(!length || r0<0 || r1<0 || !(r0+r1)) return;
    const [u,v]=frame(w), slope=(r0-r1)/length;
    const inv=1/Math.hypot(1,slope);
    paint(hex);
    for(let i=0;i<sides;i++) {
      const [x,y]=ring[i], t=i+sides;
      for(let k=0;k<3;k++) {
        const radial=x*u[k]+y*v[k];
        points[i][k]=start[k]+r0*radial;
        points[t][k]=end[k]+r1*radial;
        normals[t][k]=normals[i][k]=(radial+slope*w[k])*inv;
      }
    }
    connect(0,sides,r0>0,r1>0);
    const back=opposite(w);
    for(let i=0;i<sides;i++) {
      const j=(i+1)%sides;
      if(r0) flat(start,points[j],points[i],back);
      if(r1) flat(end,points[i+sides],points[j+sides],w);
    }
  }
  function rounded(center,[rx,ry,rz],hex,[u,v,w]) {
    if(!(rx>0 && ry>0 && rz>0)) return;
    paint(hex);
    for(let b=0;b<=bands;b++) {
      const high=(b%2)*sides;
      const [radius,z]=latitudes[b];
      for(let i=0;i<sides;i++) {
        const x=radius*ring[i][0], y=radius*ring[i][1];
        const p=points[high+i], n=normals[high+i];
        for(let k=0;k<3;k++) {
          p[k]=center[k]+rx*x*u[k]+ry*y*v[k]+rz*z*w[k];
          // The inverse transpose of the ellipsoid's scale gives its normal.
          n[k]=x/rx*u[k]+y/ry*v[k]+z/rz*w[k];
        }
        normalize(n);
      }
      if(b) connect(sides-high,high,b>1,b<bands);
    }
  }
  function ball(center,radius,hex) {
    rounded(center,typeof radius==='number'?[radius,radius,radius]:radius,hex,identity);
  }
  function ellipsoid(start,end,width,depth,hex) {
    const w=difference(end,start), length=normalize(w);
    if(!length) return;
    const center=start.map((v,k)=>(v+end[k])*.5);
    rounded(center,[width,depth,length*.5],hex,frame(w));
  }
  return {data,reset,finish,box,rod,ball,ellipsoid,tri};
}
