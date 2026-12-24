// Mirror src/collision/triangle.rs on world coordinates. Keep arithmetic
// scalar in the pair loop and allocate only when a witness improves.
const gapTriangle=(()=>{
  function consider(best,reverse,ax,ay,az,bx,by,bz) {
    const x=ax-bx, y=ay-by, z=az-bz;
    const d2=x*x+y*y+z*z;
    if(d2<best.d2 || (d2===best.d2 && !best.points)) {
      best.d2=d2;
      const a=[ax,ay,az], b=[bx,by,bz];
      best.points=reverse?[b,a]:[a,b];
    }
  }

  function face(vertices,tri,best,reverse) {
    const a=tri[0], b=tri[1], c=tri[2];
    const ux=b[0]-a[0], uy=b[1]-a[1], uz=b[2]-a[2];
    const vx=c[0]-a[0], vy=c[1]-a[1], vz=c[2]-a[2];
    const nx=uy*vz-uz*vy, ny=uz*vx-ux*vz, nz=ux*vy-uy*vx;
    const n2=nx*nx+ny*ny+nz*nz;
    if(n2===0) return; // Edges cover collapsed faces.
    function inside(x,y,z) {
      for(let j=0;j<3;j++) {
        const r=tri[j], s=tri[(j+1)%3];
        const ex=s[0]-r[0], ey=s[1]-r[1], ez=s[2]-r[2];
        const dx=x-r[0], dy=y-r[1], dz=z-r[2];
        if((ey*dz-ez*dy)*nx+(ez*dx-ex*dz)*ny+(ex*dy-ey*dx)*nz<0) return false;
      }
      return true;
    }
    function signed(p) {
      return nx*(p[0]-a[0])+ny*(p[1]-a[1])+nz*(p[2]-a[2]);
    }
    let dp=signed(vertices[0]);
    for(let i=0;i<3;i++) {
      const p=vertices[i], q=vertices[(i+1)%3], dq=signed(q);
      // An edge can pierce a face away from any vertex or other edge.
      if((dp<0 && dq>0) || (dp>0 && dq<0)) {
        const t=dp/(dp-dq);
        const x=p[0]+t*(q[0]-p[0]), y=p[1]+t*(q[1]-p[1]), z=p[2]+t*(q[2]-p[2]);
        if(inside(x,y,z)) {
          consider(best,reverse,x,y,z,x,y,z);
          return;
        }
      }
      if(dp*dp<=best.d2*n2) {
        const t=dp/n2;
        const x=p[0]-nx*t, y=p[1]-ny*t, z=p[2]-nz*t;
        if(inside(x,y,z)) consider(best,reverse,p[0],p[1],p[2],x,y,z);
      }
      dp=dq;
    }
  }

  // Every endpoint is the start of one edge. Test both directions for
  // every pair, including parallel edges and edges collapsed to a point.
  function endpoint(best,reverse,p,q,x,y,z,length2) {
    const d=(p[0]-q[0])*x+(p[1]-q[1])*y+(p[2]-q[2])*z;
    const t=d<=0?0:d>=length2?1:d/length2;
    consider(best,reverse,p[0],p[1],p[2],q[0]+x*t,q[1]+y*t,q[2]+z*t);
  }

  return function gapTriangle(a,b,best) {
    face(a,b,best,false);
    if(best.d2===0 && best.points) return;
    face(b,a,best,true);
    if(best.d2===0 && best.points) return;
    for(let i=0;i<3;i++) {
      const p=a[i], r=a[(i+1)%3];
      const ux=r[0]-p[0], uy=r[1]-p[1], uz=r[2]-p[2];
      const u2=ux*ux+uy*uy+uz*uz;
      for(let j=0;j<3;j++) {
        const q=b[j], s=b[(j+1)%3];
        const vx=s[0]-q[0], vy=s[1]-q[1], vz=s[2]-q[2];
        const v2=vx*vx+vy*vy+vz*vz;
        // Skew or coplanar segments can be closest at two interior points.
        const nx=uy*vz-uz*vy, ny=uz*vx-ux*vz, nz=ux*vy-uy*vx;
        const n2=nx*nx+ny*ny+nz*nz;
        if(n2>0) {
          const wx=q[0]-p[0], wy=q[1]-p[1], wz=q[2]-p[2];
          const t=((wy*vz-wz*vy)*nx+(wz*vx-wx*vz)*ny+(wx*vy-wy*vx)*nz)/n2;
          const u=((wy*uz-wz*uy)*nx+(wz*ux-wx*uz)*ny+(wx*uy-wy*ux)*nz)/n2;
          if(t>=0 && t<=1 && u>=0 && u<=1) {
            consider(best,false,p[0]+t*ux,p[1]+t*uy,p[2]+t*uz,q[0]+u*vx,q[1]+u*vy,q[2]+u*vz);
          }
        }
        endpoint(best,false,p,q,vx,vy,vz,v2);
        endpoint(best,true,q,p,ux,uy,uz,u2);
        if(best.d2===0 && best.points) return;
      }
    }
  };
})();
