// Allocate the same total axial space between the fixed outside parts.
// Each pair's surface distance increases by at most the change in its
// axial space. A unit step towards equal distances cannot reverse that
// pair's own error. Project back onto the nonnegative, fixed-sum simplex.
function shareSpace(spaces,distances,total) {
  const residual=spaces.map((s,i)=>s-distances[i]);
  const sorted=[...residual].sort((a,b)=>b-a);
  let sum=0, lift=0;
  for(let i=0;i<sorted.length;i++) {
    sum+=sorted[i];
    lift=(total-sum)/(i+1);
    if(i+1===sorted.length || sorted[i+1]+lift<=0) break;
  }
  return residual.map(r=>Math.max(0,r+lift));
}

function rowSpace(a,b,k) {
  return (b.center[k]-b.half[k]-(a.center[k]+a.half[k]))*1000;
}
function rowOrder(group,k) {
  return [...group].sort((a,b)=>a.center[k]-b.center[k]);
}
function rowVector(k,mm) {
  return [0,1,2].map(i=>i===k?mm/1000:0);
}

// No scene mutations. Yield during expensive searches so an axis change,
// a different selection or closing the editor cancels the pending preview.
async function equalRow(group,k,active) {
  if(group.length<3 || group.length>12 || new Set(group).size!==group.length)
    throw Error('Choose 3 to 12 different parts.');
  if(group.reduce((n,p)=>n+p.geometry.indices.length,0)>32000*3)
    throw Error('Select at most 32,000 triangles in total.');
  const order=rowOrder(group,k);
  const pairs=order.slice(1).map((b,i)=>{
    const a=order[i], space=rowSpace(a,b,k);
    return {...gapPair(a,b),space};
  });
  const available=pairs.reduce((sum,p)=>sum+p.space,0);
  if(available < -1e-6) throw Error('Not enough room on this axis. Try a different axis or row.');
  const total=Math.max(0,available);
  let spaces=pairs.map(p=>p.space), before, start=performance.now();
  for(let pass=0;pass<=64;pass++) {
    const offsets=[0], hits=[];
    for(const [i,p] of pairs.entries()) {
      if(performance.now()-start>12) {
        await new Promise(resolve=>setTimeout(resolve,0));
        if(!active()) return;
        start=performance.now();
      }
      const next=i===pairs.length-1?0:offsets[i]+(spaces[i]-p.space);
      const hit=p.measure(rowVector(k,next-offsets[i]));
      if(!pass && p.space < -1e-6 && hit.points[1][k]-hit.points[0][k]<=1e-9)
        throw Error('Parts overlap without a forward gap. Check the row axis.');
      const shift=rowVector(k,offsets[i]);
      hits.push({mm:hit.mm,points:hit.points.map(point=>point.map((v,j)=>v+shift[j]))});
      offsets.push(next);
    }
    before??=hits;
    const gaps=hits.map(hit=>hit.mm);
    if(Math.max(...gaps)-Math.min(...gaps)<=.0001 && spaces.every(s=>s>=-1e-6)) {
      const moves=new Map();
      for(let i=1;i<order.length-1;i++) moves.set(order[i],rowVector(k,offsets[i]));
      return {order,before,hits,moves,offsets};
    }
    const adjusted=shareSpace(spaces,gaps,total);
    if(adjusted.every((s,i)=>Math.abs(s-spaces[i])<1e-10)) break;
    spaces=adjusted;
  }
  throw Error('No equal spacing found. Check side offsets or try a different axis.');
}

function rowRecipe(scene,order,k) {
  const literal=name=>name.startsWith('$')?'$'+name:name;
  const moving=new Set(order.slice(1,-1).map(p=>p.name));
  const lockParts=scene.parts.filter(p=>!moving.has(p.name)).map(p=>literal(p.name));
  const args={parts:order.map(p=>literal(p.name)),axis:'xyz'[k],spacing:'surface'};
  return {lockParts,steps:[{op:'scene_distribute',args}]};
}
