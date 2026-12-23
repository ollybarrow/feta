// The ID pass chooses a part. Reconstruct the point on triangles, without
// using the quantised depth channel. Coordinates here are CSS pixels and
// eye-axis metres. Keep the projection for subsequent taps at this view.
const probeCache=new WeakMap();
function probeProjection(p,axes,offset,scale) {
  const {xyz}=p.geometry;
  const key=[axes,offset,scale].join(',');
  const cached=probeCache.get(xyz);
  if(cached?.key===key) return cached.q;
  const q=cached?.q||new Float64Array(xyz.length);
  const [r,u,e]=axes;
  for(let i=0;i<q.length;i+=3) {
    const x=xyz[i], y=xyz[i+1], z=xyz[i+2];
    q[i]=offset[0]+scale*(x*r[0]+y*r[1]+z*r[2]);
    q[i+1]=offset[1]-scale*(x*u[0]+y*u[1]+z*u[2]);
    q[i+2]=offset[2]+x*e[0]+y*e[1]+z*e[2];
  }
  probeCache.set(xyz,{key,q});
  return q;
}

// Keep only triangles overlapping the snap window. Indices in the shared
// thumbnail and motion streams are XYZ offsets, not vertex numbers.
function probeWindow(p,q,x,y,radius) {
  const {indices}=p.geometry, faces=[];
  for(let i=0;i<indices.length;i+=3) {
    const a=indices[i], b=indices[i+1], c=indices[i+2];
    if(Math.min(q[a],q[b],q[c])>x+radius || Math.max(q[a],q[b],q[c])<x-radius
      || Math.min(q[a+1],q[b+1],q[c+1])>y+radius || Math.max(q[a+1],q[b+1],q[c+1])<y-radius)
      continue;
    const area=(q[b]-q[a])*(q[c+1]-q[a+1])-(q[c]-q[a])*(q[b+1]-q[a+1]);
    if(Math.abs(area)>1e-12) faces.push(a,b,c,area);
  }
  return {p,q,faces};
}

// Orthographic projection preserves barycentric weights. Test both face
// orientations, including open sheets. Larger eye coordinates are nearer.
function probeFront(groups,x,y) {
  let depth=-Infinity, hit=null;
  for(const {p,q,faces} of groups) {
    for(let i=0;i<faces.length;i+=4) {
      const a=faces[i], b=faces[i+1], c=faces[i+2], area=faces[i+3];
      const dx=x-q[a], dy=y-q[a+1];
      const t=(dx*(q[c+1]-q[a+1])-dy*(q[c]-q[a]))/area;
      if(t < -1e-9 || t > 1+1e-9) continue;
      const s=(dy*(q[b]-q[a])-dx*(q[b+1]-q[a+1]))/area;
      if(s < -1e-9 || t+s > 1+1e-9) continue;
      const z=q[a+2]*(1-t-s)+q[b+2]*t+q[c+2]*s;
      if(z>depth) {
        depth=z;
        hit={p,a,b,c,t,s,depth};
      }
    }
  }
  return hit;
}

function probeVertex(groups,group,x,y,w,h) {
  const {p,q,faces}=group, candidates=new Set();
  for(let i=0;i<faces.length;i+=4) {
    candidates.add(faces[i]);
    candidates.add(faces[i+1]);
    candidates.add(faces[i+2]);
  }
  const dist=i=>(x-q[i])**2+(y-q[i+1])**2;
  const near=[...candidates].filter(i=>dist(i)<=100
    && q[i]>=0 && q[i]<=w && q[i+1]>=0 && q[i+1]<=h);
  near.sort((a,b)=>dist(a)-dist(b)||q[b+2]-q[a+2]);
  // Bound work on pathological overdraw. If visibility cannot be established
  // within budget, the ordinary unsnapped intersection is still valid.
  let remaining=8e6;
  const cost=groups.reduce((n,g)=>n+g.faces.length,0);
  for(const i of near) {
    remaining-=cost;
    if(remaining<0) break;
    const front=probeFront(groups,q[i],q[i+1]);
    if(front && front.depth<=q[i+2]+1e-9)
      return {p,pointM:p.center.map((v,k)=>v+p.geometry.xyz[i+k]),kind:'vertex'};
  }
  return null;
}

function surfaceProbe({part,u,v},axes,mid,scale,w,h,x,y,snap) {
  if(!part?.geometry || x<0 || x>=w || y<0 || y>=h) return null;
  const groups=[];
  const radius=Math.max(snap?10:0,Math.abs(u*w-x),Math.abs(v*h-y))+1e-7;
  for(const p of parts) {
    if(!p.geometry) continue;
    const offset=axes.map((axis,i)=>dot(axis,p.center)-mid[i]);
    offset[0]=w/2+scale*offset[0];
    offset[1]=h/2-scale*offset[1];
    // Only project meshes whose screen-space bounds touch the window.
    if(Math.abs(offset[0]-x)>radius+scale*dot(abs(axes[0]),p.half)
      || Math.abs(offset[1]-y)>radius+scale*dot(abs(axes[1]),p.half)) continue;
    const group=probeWindow(p,probeProjection(p,axes,offset,scale),x,y,radius);
    if(group.faces.length) groups.push(group);
  }
  let hit=probeFront(groups,x,y);
  // A silhouette can contain the GPU pixel centre but miss the pointer.
  if(hit?.p!==part) hit=probeFront(groups,u*w,v*h);
  if(hit?.p!==part) return null;
  if(snap) {
    const vertex=probeVertex(groups,groups.find(g=>g.p===part),x,y,w,h);
    if(vertex) return vertex;
  }
  const {a,b,c,t,s,p}=hit, {xyz}=p.geometry;
  const pointM=p.center.map((v,k)=>v+xyz[a+k]*(1-t-s)+xyz[b+k]*t+xyz[c+k]*s);
  return {p,pointM,kind:'surface'};
}
