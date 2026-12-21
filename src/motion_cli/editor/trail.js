// Track the same rest-space point through the entire hierarchy, including when
// a parent joint has no mesh and its first part lives on a child joint.
function trailPart(motion) {
  const {part,plan,active} = motion.state;
  if (part) return motion.parts.get(part);
  const queue = [active];
  for (const id of queue) {
    for (const j of plan.joints) {
      if (j.parent !== id) continue;
      if (j.parts.length) return motion.parts.get(j.parts[0].slice(5));
      queue.push(j.id);
    }
  }
}

function transformed(point,m,w=1) {
  if (!m) return point;
  const [x,y,z] = point;
  return [0,1,2].map(i => m[i]*x+m[i+3]*y+m[i+6]*z+w*m[i+9]);
}

function trailSamples({rig,owners,plan},mesh) {
  const id = owners.get(mesh.name);
  const joints = new Map(plan.joints.map(j => [j.id,j]));
  const keys = new Set([0,plan.duration]);
  const dependencies = new Set([id]);
  let turns=false, smooth=false;
  for (const name of dependencies) {
    const j = joints.get(name);
    if (j.parent) dependencies.add(j.parent);
    if (j.drive) dependencies.add(j.drive.joint);
    for (const [t] of j.keys ?? []) keys.add(t);
    turns ||= j.kind==='hinge';
    smooth ||= j.ease==='smooth';
  }

  // Linear sliders follow straight segments between keys, even at low FPS.
  // Add poses for baked easing and sub-frame samples for rotating ancestors.
  const budget = Math.max(128,Math.min(1024,Math.floor(4096/joints.size)));
  const times = new Set(keys);
  if (turns || smooth) {
    const steps = turns ? Math.min(12,Math.floor((budget-1)/(rig.times.length-1))) : 1;
    const stride = Math.max(1,Math.ceil(rig.times.length/budget));
    for (let i=0; i<rig.times.length-1; i+=stride) {
      const t = rig.times[i];
      times.add(t);
      for (let s=1; s<steps; ++s) times.add(t+(rig.times[i+1]-t)*s/steps);
    }
  }
  // Bound pose evaluations on dense clips. Prefer authored corners to fillers.
  const fillers = [...times].filter(t => !keys.has(t));
  const spare = budget-keys.size;
  if (spare>0 && fillers.length>spare) {
    times.clear();
    for (const t of keys) times.add(t);
    for (let i=0; i<spare; ++i) times.add(fillers[Math.floor((i+.5)*fillers.length/spare)]);
  }
  const sorted = [...(spare>0 ? times : keys)].sort((a,b)=>a-b);
  const count = Math.min(sorted.length,budget);
  return Array.from({length:count},(_,i) => {
    const t = sorted[Math.round(i*(sorted.length-1)/(count-1))];
    const matrix = rig.pose(t).get(id).matrix;
    return {point:transformed(mesh.center,matrix),matrix,key:keys.size<=36 && keys.has(t)};
  });
}

function createTrail(motion) {
  let rig,active,part,mesh,samples,camera,anchor;
  function pin(point) {
    if (point) trace();
    anchor=point;
    camera=undefined;
  }
  function trace() {
    const current=motion.state;
    // A rig is replaced by edits and by undo. Scrubbing only changes its time.
    if (rig!==current.rig || active!==current.active || part!==current.part) {
      if (part!==current.part) pin();
      ({rig,active,part}=current);
      mesh=trailPart(motion);
      samples=trailSamples(current,mesh);
      camera=undefined;
    }
    return {mesh,samples};
  }
  function draw(project,viewKey) {
    trace();
    if (camera!==viewKey) {
      camera=viewKey;
      const screen = s => project(anchor ? transformed(anchor,s.matrix) : s.point);
      const [u,v]=screen(samples[0]);
      let d='', marks='', visible=false;
      for (const sample of samples) {
        const [x,y]=screen(sample);
        visible ||= Math.hypot(x-u,y-v)>3;
        d+=(d ? 'L' : 'M')+x.toFixed(2)+','+y.toFixed(2);
        if (sample.key) marks+='M'+x.toFixed(2)+','+(y-3).toFixed(2)+'l3 3-3 3-3-3Z';
      }
      $('trail').setAttribute('d',visible ? d : '');
      $('trailKeys').setAttribute('d',visible ? marks : '');
    }
    return mesh;
  }
  return {trace,draw,pin,get anchor() {return anchor;}};
}
