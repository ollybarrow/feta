// Compile the same shared motion timeline as src/motion. Browser previews use
// rest-space transforms, independent of the mesh format or camera direction.
function compileRig({duration, fps, joints}) {
  const fail = message => { throw Error(message); };
  const vector = (v,n) => Array.isArray(v) && v.length === n && [...v].every(Number.isFinite);
  const coordinate = v => vector(v,3) && v.every(x => Math.abs(x) <= 1e9);
  if (!Number.isFinite(duration) || duration < .001 || duration > 120)
    fail('Use a duration from 0.001 to 120 seconds.');
  if (!Number.isInteger(fps) || fps < 1 || fps > 120) fail('Use 1–120 whole frames per second.');
  // An empty draft is the unrigged model. A native export needs at least one joint.
  if (!Array.isArray(joints) || joints.length > 120) fail('Use at most 120 joints.');

  // Authored times win over coincident frame samples, including off-grid keys
  // that round to the same float32 as a frame boundary.
  const byTime = new Map([[0,0],[Math.fround(duration),duration]]);
  const pending = new Map();
  for (const joint of joints) {
    if (!joint || typeof joint.id !== 'string' || !joint.id.trim()) fail('Each joint needs an ID.');
    const {id,kind,axis,pivot,parent,drive,keys=[],ease='linear',limits} = joint;
    const invalid = message => fail(id+' · '+message);
    if (pending.has(id)) invalid('Duplicate joint ID.');
    if (!['hinge','slider'].includes(kind)) invalid('Choose hinge or slider.');
    if (joint.end != null || joint.to != null) invalid('Only links support end and to.');
    if (!coordinate(axis) || !Math.hypot(...axis)) invalid('Use a nonzero XYZ axis.');
    if ((kind === 'hinge' || pivot != null) && !coordinate(pivot)) invalid('Use an XYZ pivot in metres.');
    if (limits != null && (!vector(limits,2) || limits[0] > limits[1]))
      invalid('Specify limits in increasing order.');
    if (!['linear','smooth'].includes(ease)) invalid('Choose linear or smooth easing.');
    if (!Array.isArray(keys)) invalid('Expected a list of keys.');
    if (drive != null) {
      if (keys.length || ease !== 'linear') invalid('A drive replaces keys and easing.');
      if (typeof drive.joint !== 'string' || !Number.isFinite(drive.ratio) ||
          ('offset' in drive && !Number.isFinite(drive.offset)))
        invalid('Specify a drive joint, ratio and optional offset.');
    } else if (!keys.length) invalid('Add at least one key.');
    let previous = -1;
    for (const key of keys) {
      if (!vector(key,2) || key[0] < 0 || key[0] > duration || key[0] <= previous)
        invalid('Keys need increasing times within the clip and finite values.');
      const t = key[0], tick = Math.fround(t);
      if (byTime.has(tick) && Math.abs(t-byTime.get(tick)) > 1e-12)
        invalid('Two key times coincide at glTF precision.');
      byTime.set(tick,t);
      if (byTime.size > 16000) fail('Motion exceeds 16,000 samples.');
      previous = t;
    }
    pending.set(id,{id,parent,kind,axis:axis.map(x => x/Math.hypot(...axis)),pivot:pivot?.slice(),
      drive,keys,ease,limits,invalid});
  }
  for (let i=0; i<Math.ceil(duration*fps); i++) {
    const time = i/fps, tick = Math.fround(time);
    if (!byTime.has(tick)) byTime.set(tick,time);
  }
  const times = [...byTime.values()].sort((a,b) => a-b);
  if (times.length > 16000 || times.length*joints.length > 200000)
    fail('Motion exceeds the sample budget. Reduce duration, frame rate or joint count.');

  // Both clocks are ordered. Advance once per key while preparing all samples.
  function sampleKeys({keys,ease}) {
    let i = 0;
    return t => {
      while (i < keys.length && keys[i][0] < t) i++;
      if (!i) return keys[0][1];
      const [start,a] = keys[i-1];
      if (i === keys.length) return a;
      const [end,b] = keys[i];
      const f = (t-start)/(end-start);
      return a + (b-a)*(ease === 'smooth' ? f*f*(3-2*f) : f);
    };
  }
  const tracks = new Map();
  while (pending.size) {
    const before = pending.size;
    for (const [id,joint] of pending) {
      const {parent,drive,limits,invalid} = joint;
      if ((parent != null && !tracks.has(parent)) || (drive && !tracks.has(drive.joint))) continue;
      const sample = drive ?
        (_,i) => tracks.get(drive.joint).values[i]*drive.ratio + (drive.offset ?? 0) :
        sampleKeys(joint);
      const values = new Float64Array(times.length);
      for (const [i,t] of times.entries()) {
        const value = sample(t,i);
        if (!Number.isFinite(value) || Math.abs(value) > 1e9) invalid('Joint value out of range.');
        if (limits && (value < limits[0]-1e-10 || value > limits[1]+1e-10))
          invalid('Joint exceeds its limits at '+t+' s.');
        if (i && joint.kind === 'hinge' && Math.abs(value-values[i-1]) >= 179.999)
          invalid('Rotation reaches 180° per sample. Increase the frame rate or space out keys.');
        values[i] = value;
      }
      tracks.set(id,{...joint,values});
      pending.delete(id);
    }
    if (pending.size === before) fail('Missing dependency or cycle among '+[...pending.keys()].join(', ')+'.');
  }

  // Column-major 3×4 affine matrices. Rotate around a rest-space pivot by
  // translating through p - R*p, then compose with the parent's world frame.
  function local({axis,pivot,kind},value) {
    const [x,y,z] = axis;
    if (kind === 'slider') return [1,0,0,0,1,0,0,0,1,x*value,y*value,z*value];
    const angle = value*Math.PI/180, c = Math.cos(angle), s = Math.sin(angle), h = 1-c;
    const m = [
      c+x*x*h, x*y*h+z*s, x*z*h-y*s,
      x*y*h-z*s, c+y*y*h, y*z*h+x*s,
      x*z*h+y*s, y*z*h-x*s, c+z*z*h
    ];
    for (let i=0; i<3; i++)
      m.push(pivot[i] - (m[i]*pivot[0] + m[i+3]*pivot[1] + m[i+6]*pivot[2]));
    return m;
  }
  function compose(parent,m) {
    if (!parent) return m;
    return m.map((_,i) => {
      const r = i%3, k = i-r;
      return parent[r]*m[k] + parent[r+3]*m[k+1] + parent[r+6]*m[k+2] + (k === 9 ? parent[i] : 0);
    });
  }
  function pose(seconds) {
    if (!Number.isFinite(seconds)) fail('Use a finite time in seconds.');
    const t = Math.min(duration,Math.max(0,seconds));
    let a = 0, b = times.length-1;
    while (b-a > 1) {
      const mid = (a+b) >> 1;
      if (times[mid] <= t) a = mid;
      else b = mid;
    }
    const f = (t-times[a])/(times[b]-times[a]);
    const result = new Map();
    // For a fixed axis below 180° per sample, linear angle interpolation
    // follows the same short arc as glTF quaternion slerp.
    for (const [id,joint] of tracks) {
      const value = joint.values[a]*(1-f)+joint.values[b]*f;
      const matrix = compose(result.get(joint.parent)?.matrix,local(joint,value));
      result.set(id,{value,matrix});
    }
    for (const state of result.values()) state.matrix = new Float32Array(state.matrix);
    return result;
  }
  return {times,pose};
}
