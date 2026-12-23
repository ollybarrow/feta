// Each wall projects to a parallelogram. Invert its orthographic projection
// once, then walk horizontal spans with constant texture and shadow steps.
function motionRoom(room) {
  const rgb=(r,g,b)=>0xff000000 | (r+.5) | ((g+.5)<<8) | ((b+.5)<<16);
  const atlas=(n,sample)=>{
    const pixels=new Uint32Array(n*n);
    for(let j=0;j<n;j++) for(let i=0;i<n;i++)
      pixels[j*n+i]=sample((i+.5)/n,(j+.5)/n);
    return {pixels,n};
  };
  // Bake the wall wash, baseboard and corner shading once. The rear and
  // side walls share the same gradients in wall-local coordinates.
  const plaster=atlas(128,(u,v)=>{
    const x=6*u-3, y=v*3;
    if(y<.096) return rgb(241,234,218);
    const wash=.993+.01*Math.cos(3*x-2*y)-.035*Math.abs(x)/3;
    const t=wash-.09*Math.exp(-4*(3-Math.abs(x)))-.07*Math.exp(-5*(y-.09));
    return rgb(234*t,226*t,209*t);
  });
  const ceiling=atlas(1,()=>rgb(219,204,189));
  // One repeating 10x10 block of the five-to-one herringbone planks.
  const wood=atlas(128,(u,v)=>{
    const x=10*u, y=10*v, a=Math.floor(x), b=Math.floor(y);
    const d=(a-b+10)%10, across=d<5, j=across?d:9-d;
    const s=across?x-a:y-b, t=across?y-b:x-a;
    const key=across?((a-j+10)%10)*31+b:((b-j+10)%10)*31+a;
    const id=Math.sin(key*43.3+(across?1:0))*43758.5;
    const grain=Math.sin(t*60+3*Math.sin(s+j)+id);
    const edge=Math.min(j+s,5-j-s,t,1-t);
    const tone=(.86+.3*(id-Math.floor(id))+.04*grain)*(edge<.04?.89:1);
    return rgb(160*tone+9,118*tone+8,81*tone+7);
  });
  const base=[room.x,room.floor,room.wall];
  function scan(frame,texture,i,end,col,row,z,s,q,du,dv,dz,ds,dt) {
    const {pixels,n}=texture, mask=n-1;
    const {color,receivers,light}=frame;
    for(;i<end;i++) {
      color[i]=pixels[(col&mask)+(row&mask)*n];
      receivers[i]=z;
      light[i]=s>=0 && s<192 && q>=0 && q<160 ? (s|0)+192*(q|0) : -1;
      col+=du; row+=dv; z+=dz; s+=ds; q+=dt;
    }
  }
  let spans=new Int32Array(0);
  return function backdrop(frame) {
    const {color,light,width,height,axes,origin,scale}=frame;
    const [right,up,eye]=axes, step=1/(scale*room.size);
    const corner=origin.map((v,k)=>(v-base[k])/room.size+
      step*((.5-width*.5)*right[k]+(height*.5-.5)*up[k]));
    color.fill(rgb(233,225,207));
    light.fill(-1);
    // Two walls can hide separate intervals of the extended floor. Skip
    // their pixels but retain visible floor outside the cutaway corners.
    if(spans.length<4*height) spans=new Int32Array(4*height);
    else spans.fill(0);
    function face(axis,plane,u,left,w,v,bottom,h,texture) {
      if(Math.abs(eye[axis])<1e-8) return;
      const {n}=texture;
      const t=(plane-corner[axis])/eye[axis];
      const p=corner.map((a,k)=>a+t*eye[k]);
      const dx=right.map((a,k)=>step*(a-right[axis]*eye[k]/eye[axis]));
      const dy=up.map((a,k)=>step*(up[axis]*eye[k]/eye[axis]-a));
      const su=texture===wood?n/1.25:n/w, sv=texture===wood?n/1.25:n/h;
      const du=su*dx[u], dv=sv*dx[v];
      const dz=dx[2], ds=30*(dx[0]+.36*dx[2]), dt=160/5.2*(dx[1]-.87*dx[2]);
      for(let j=0;j<height;j++) {
        const a=p[u]+dy[u]*j-left, b=p[v]+dy[v]*j-bottom;
        let first=0, last=width;
        if(Math.abs(dx[u])<1e-10) {
          if(a<0 || a>=w) continue;
        } else {
          const l=-a/dx[u], r=(w-a)/dx[u];
          first=Math.max(first,Math.ceil(Math.min(l,r)));
          last=Math.min(last,Math.ceil(Math.max(l,r)));
        }
        if(Math.abs(dx[v])<1e-10) {
          if(b<0 || b>=h) continue;
        } else {
          const l=-b/dx[v], r=(h-b)/dx[v];
          first=Math.max(first,Math.ceil(Math.min(l,r)));
          last=Math.min(last,Math.ceil(Math.max(l,r)));
        }
        if(first>=last) continue;
        const slot=4*j;
        if(axis!==1) {
          if(first<spans[slot+2]) {
            spans[slot]=first;
            spans[slot+1]=last;
          } else {
            spans[slot]=spans[slot+2];
            spans[slot+1]=spans[slot+3];
            spans[slot+2]=first;
            spans[slot+3]=last;
          }
        }
        const x=p[0]+j*dy[0], y=p[1]+j*dy[1], z=p[2]+j*dy[2];
        const s=96+30*(x+.36*z), q=56+160/5.2*(y-.87*z);
        const limit=texture===wood?slot+4:slot;
        for(let k=slot;k<=limit && first<last;k+=2) {
          const end=k===limit?last:Math.min(last,spans[k]);
          if(end>first) scan(frame,texture,width*j+first,width*j+end,
            a*su+first*du,b*sv+first*dv,z+first*dz,s+first*ds,q+first*dt,du,dv,dz,ds,dt);
          if(k<limit) first=Math.max(first,spans[k+1]);
        }
      }
    }
    face(0,eye[0]>0?-3:3,2,0,5,1,0,3,plaster);
    face(2,eye[2]>0?0:5,0,-3,6,1,0,3,plaster);
    if(eye[1]>0) face(1,0,0,-10,20,2,-10,20,wood);
    else face(1,3,0,-3,6,2,0,5,ceiling);
  };
}
