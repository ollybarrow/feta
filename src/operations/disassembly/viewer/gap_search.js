// World-space triangles from the indexed stream used for surface picking.
// Keep a tree only for the current pair. B's translation never rebuilds it.
function gapTree(part) {
  const {indices,xyz}=part.geometry;
  const vertex=i=>part.center.map((c,k)=>c+xyz[i+k]);
  const faces=[];
  for(let i=0;i<indices.length;i+=3)
    faces.push([vertex(indices[i]),vertex(indices[i+1]),vertex(indices[i+2])]);
  function split(batch) {
    const lo=[Infinity,Infinity,Infinity], hi=[-Infinity,-Infinity,-Infinity];
    for(const face of batch) for(const p of face) for(let i=0;i<3;i++) {
      lo[i]=Math.min(lo[i],p[i]);
      hi[i]=Math.max(hi[i],p[i]);
    }
    if(batch.length<=4) return {lo,hi,batch};
    const span=hi.map((v,k)=>v-lo[k]), axis=span.indexOf(Math.max(...span));
    const key=f=>f[0][axis]+f[1][axis]+f[2][axis];
    batch.sort((a,b)=>key(a)-key(b));
    const m=batch.length>>1;
    return {lo,hi,size:span[axis],left:split(batch.slice(0,m)),right:split(batch.slice(m))};
  }
  return split(faces);
}

function gapPair(a,b) {
  if(!a.geometry || !b.geometry || a.geometry.indices.length+b.geometry.indices.length>3*32000)
    throw Error('Select two parts with at most 32,000 triangles combined.');
  const first=gapTree(a), second=gapTree(b);
  function measure(shift) {
    const best={d2:Infinity,points:null};
    let remaining=200000;
    function bound(s,t) {
      let d2=0;
      for(let k=0;k<3;k++) {
        const d=Math.max(0,t.lo[k]+shift[k]-s.hi[k],s.lo[k]-t.hi[k]-shift[k]);
        d2+=d*d;
      }
      return d2;
    }
    function visit(s,t,lower) {
      if(lower>=best.d2) return;
      if(--remaining<0) throw Error('Gap search limit reached. Try simpler parts.');
      if(s.batch && t.batch) {
        remaining-=s.batch.length*t.batch.length;
        for(const face of t.batch) {
          const moved=face.map(p=>[p[0]+shift[0],p[1]+shift[1],p[2]+shift[2]]);
          for(const fixed of s.batch) {
            gapTriangle(fixed,moved,best);
            if(best.d2<=lower) return;
          }
        }
        return;
      }
      const branch=t.batch || s.size>=t.size?s:t;
      const left=branch===s?[s.left,t]:[s,t.left], right=branch===s?[s.right,t]:[s,t.right];
      const l=bound(...left), r=bound(...right);
      if(l<=r) {visit(...left,l);visit(...right,r)}
      else {visit(...right,r);visit(...left,l)}
    }
    visit(first,second,0);
    if(!best.points || !Number.isFinite(best.d2)) throw Error('No measurable triangle pair.');
    return {mm:Math.sqrt(best.d2)*1000,points:best.points};
  }

  // When the intervals are ordered, every point-pair distance increases
  // monotonically as the parts separate. Their minimum does too.
  function directions(shift) {
    return shift.map((v,k)=>{
      const forward=second.lo[k]+v-first.hi[k], reverse=first.lo[k]-second.hi[k]-v;
      const space=Math.max(forward,reverse)*1000;
      return space>=-1e-9?{sign:forward>=reverse?1:-1,space:Math.max(0,space)}:null;
    });
  }
  return {measure,directions};
}

// Stay on the same side of A. At zero box separation the surfaces may
// still be far apart, e.g. for two curved sheets or a part above a hole.
async function solveGap(pair,shift,axis,target,current,active) {
  const direction=pair.directions(shift)[axis];
  if(!direction) throw Error('Separate the bounds on this axis first.');
  const {space,sign}=direction;
  const at=distance=>{
    const moved=[...shift];
    moved[axis]+=sign*(distance-space)/1000;
    return {shift:moved,result:pair.measure(moved)};
  };
  const initial={shift,result:current};
  if(Math.abs(current.mm-target)<1e-8) return initial;
  const low=target<current.mm?at(0):initial;
  if(low.result.mm>target+.0001) throw Error('Target too small on this axis. Try another offset.');
  if(Math.abs(low.result.mm-target)<=.0001) return low;
  let l=target<current.mm?0:space, h=target;
  let fl=low.result.mm, fh=target;
  for(let i=0;i<41;i++) {
    if(!active()) return;
    const f=i===0?1:i>5?.5:Math.min(.9,Math.max(.1,(target-fl)/(fh-fl)));
    const trial=l+f*(h-l), next=at(trial);
    const d=next.result.mm;
    if(Math.abs(d-target)<=.0001) return next;
    if(d<target) {l=trial;fl=d}
    else {h=trial;fh=d}
    await new Promise(resolve=>setTimeout(resolve,0));
  }
  throw Error('Gap did not converge. Try a different axis.');
}
