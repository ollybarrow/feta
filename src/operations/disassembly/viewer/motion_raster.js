// Orthographic scan conversion for software WebGL machines. Pixel centres
// lie on integer coordinates here. The same triangles feed the light pass.
function motionTriangle(frame,ax,ay,az,bx,by,bz,cx,cy,cz,ink,tag) {
  const {width,height,depth,color,ids}=frame;
  if(ay>by) {
    let t=ax;ax=bx;bx=t;t=ay;ay=by;by=t;t=az;az=bz;bz=t;
  }
  if(ay>cy) {
    let t=ax;ax=cx;cx=t;t=ay;ay=cy;cy=t;t=az;az=cz;cz=t;
  }
  if(by>cy) {
    let t=bx;bx=cx;cx=t;t=by;by=cy;cy=t;t=bz;bz=cz;cz=t;
  }
  const first=Math.max(0,Math.ceil(ay)), last=Math.min(height,Math.ceil(cy));
  if(first>=last) return;
  const dy=cy-ay, slope=(cx-ax)/dy, dz=(cz-az)/dy;
  const span=bx-ax-(by-ay)*slope;
  if(Math.abs(span)<1e-8) return;
  const step=(bz-az-(by-ay)*dz)/span;
  const top=by===ay?0:(bx-ax)/(by-ay), bottom=cy===by?0:(cx-bx)/(cy-by);
  for(let y=first;y<last;y++) {
    const x=ax+slope*(y-ay), other=y<by?ax+top*(y-ay):bx+bottom*(y-by);
    const l=Math.max(0,Math.ceil(Math.min(x,other)));
    const r=Math.min(width,Math.ceil(Math.max(x,other)));
    let d=az+dz*(y-ay)+step*(l-x);
    for(let i=y*width+l,end=y*width+r;i<end;i++,d+=step) {
      if(d<=depth[i]) continue;
      depth[i]=d;
      if(color) {
        color[i]=ink;
        ids[i]=tag;
      }
    }
  }
}

function motionRgb(r,g,b) {
  return 0xff000000|Math.min(255,r*255)|(Math.min(255,g*255)<<8)|(Math.min(255,b*255)<<16);
}

// Use the local position of each visible sample for the painted bands. A
// single triangle can span several bands, especially on the board's back.
function motionPaint(x,y,z,base) {
  z+=.089;
  if(z>.009 && Math.abs(x)<.52)
    return z>.047 && Math.abs(y)<.107?0xef5d2b:0x2d353d;
  const band=x-.51*y;
  if(band>.515) return 0xef5d2b;
  if(Math.abs(band-.459)<.035 || Math.abs(band+.47)<.027) return 0xf9f7e7;
  if(Math.abs(band-.395)<.006 || Math.abs(band+.413)<.006) return 0xef5d2b;
  if(Math.abs(x)+y*.57<.046 && y>-.064) return y>.044?0xef5d2b:0xf9f7e7;
  return base;
}

function motionPattern(frame) {
  const {axes:[r,u,e],width,height,color,ids,depth,origin,scale}=frame;
  const t=payload.tilt||0, s=Math.sin(t), c=Math.cos(t);
  const [ox,oy,oz]=sub(origin,payload.moved);
  const [red,green,blue]=payload.rgb;
  const base=(red*255<<16)|(green*255<<8)|(blue*255|0);
  for(let y=0,i=0;y<height;y++) {
    const b=(height*.5-y-.5)/scale;
    for(let x=0;x<width;x++,i++) {
      if(ids[i]!==payload.motionId) continue;
      const a=(x+.5-width*.5)/scale,d=depth[i];
      const py=oy+r[1]*a+u[1]*b+e[1]*d, pz=oz+r[2]*a+u[2]*b+e[2]*d;
      const ink=motionPaint(ox+r[0]*a+u[0]*b+e[0]*d,c*py+s*pz,c*pz-s*py,base);
      const k=(color[i]&255)/204/255;
      color[i]=motionRgb((ink>>16)*k,(ink>>8&255)*k,(ink&255)*k);
    }
  }
}
