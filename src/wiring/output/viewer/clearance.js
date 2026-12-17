// Orthographic projection, in millimetres. Approximate each housing by a
// box behind the exit face, retaining exact routes and pin coordinates.
const canvas=el('canvas'), ctx=canvas.getContext('2d');
const zero=[0,0,0];
const plus=(p,v,k)=>p.map((x,i)=>x+k*v[i]);
const minus=(p,q)=>plus(p,q,-1);
const dot=(a,b)=>a[0]*b[0]+a[1]*b[1]+a[2]*b[2];
const cross=([a,b,c],[x,y,z])=>[b*z-c*y,c*x-a*z,a*y-b*x];
const lo=[Infinity,Infinity,Infinity],hi=lo.map(x=>-x);
function bound(p) {
  for(let i=0;i<3;++i) {
    lo[i]=Math.min(lo[i],p[i]); hi[i]=Math.max(hi[i],p[i]);
  }
}
const housings=connectors.map(c=>{
  const right=cross(c.up,c.exit), pitch=c.pitch_mm;
  const width=pitch*(c.pins.length/c.rows+.6), height=pitch*(c.rows+.6);
  const depth=c.kind==='anchor'?0:pitch*2.8;
  const corners=[];
  for(let i=0;i<8;i++) {
    let pt=plus(c.at_mm,right,i&1?width/2:-width/2);
    pt=plus(pt,c.up,i&2?height/2:-height/2);
    pt=plus(pt,c.exit,i&4?-depth:0);
    bound(pt);
    corners.push(pt);
  }
  return {c,corners,center:plus(c.at_mm,c.exit,-depth/2)};
});
// Match tray.rs: each end is centred on its full outer rectangle. Keep
// the three solids separate so the open channel is available to a wire.
const channels=new Map(trays.map(t=>{
  const {start_mm:start,end_mm:end,up,width_mm:w,height_mm:h,wall_mm:wall}=t;
  const axis=minus(end,start).map(v=>v/t.length_mm),right=cross(up,axis);
  function box(x0,x1,y0,y1) {
    const corners=[];
    for(const pt of [start,end]) for(const y of [y0,y1]) for(const x of [x0,x1]) {
      const corner=plus(plus(pt,right,x),up,y);
      corners.push(corner);
      bound(corner);
    }
    // Tray axes are world-aligned. Opposite corners give the box bounds.
    const low=corners[0].map((x,i)=>Math.min(x,corners[7][i]));
    const high=corners[0].map((x,i)=>Math.max(x,corners[7][i]));
    return {corners,low,high};
  }
  const floor=wall-h/2;
  const boxes=[box(-w/2,w/2,-h/2,floor),box(-w/2,wall-w/2,floor,h/2),box(w/2-wall,w/2,floor,h/2)];
  return [t,{boxes,center:plus(start,axis,t.length_mm/2),gaps:new Map()}];
}));
// As in clearance.rs, minimise squared centreline distance on each
// interval between box planes. This handles bends and diagonal entries.
function segmentGap2(a,b,{low,high}) {
  const d=minus(b,a),cuts=[0,1];
  for(let i=0;i<3;i++) if(d[i]!==0) {
    for(const edge of [low[i],high[i]]) {
      const u=(edge-a[i])/d[i];
      if(u>0&&u<1) cuts.push(u);
    }
  }
  cuts.sort((a,b)=>a-b);
  let best=Infinity;
  for(let j=1;j<cuts.length;j++) {
    const left=cuts[j-1],right=cuts[j],mid=(left+right)/2;
    if(left===right) continue;
    let speed=0,offset=0;
    for(let i=0;i<3;i++) {
      const v=a[i]+mid*d[i];
      if(v<low[i]||v>high[i]) {
        speed+=d[i]*d[i];
        offset+=d[i]*((v<low[i]?low[i]:high[i])-a[i]);
      }
    }
    const u=speed===0?left:Math.max(left,Math.min(right,offset/speed));
    let distance=0;
    for(let i=0;i<3;i++) {
      const v=a[i]+u*d[i];
      distance+=Math.max(0,low[i]-v,v-high[i])**2;
    }
    best=Math.min(best,distance);
  }
  return best;
}
function trayGap(t,w) {
  const {boxes,gaps}=channels.get(t);
  if(!gaps.has(w)) {
    const line=w.points_mm;
    let gap=Infinity;
    for(const box of boxes) for(let i=1;i<line.length;i++) {
      gap=Math.min(gap,segmentGap2(line[i-1],line[i],box));
    }
    gaps.set(w,Math.sqrt(gap)-outside(w)/2);
  }
  return gaps.get(w);
}
for(const w of wires) for(const p of w.points_mm) bound(p);
if(!isFinite(lo[0])) bound(zero);
const center=lo.map((v,i)=>(v+hi[i])/2);
