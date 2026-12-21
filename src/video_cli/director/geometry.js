// Float32 positions and normals followed by eight material bytes, little endian.
function createGeometry(scene, livePose) {
  function decode(text) {
    const raw = atob(text);
    const bytes = new Uint8Array(raw.length);
    for (let i=0; i<raw.length; ++i) bytes[i] = raw.charCodeAt(i);
    return bytes.buffer;
  }
  const vertices = new Float32Array(decode(scene.vertices));
  const indices = new Uint32Array(decode(scene.indices));
  const tracks = new Map();
  scene.motion?.tracks.forEach((s,i) => {
    if (s) tracks.set(scene.parts[i],new Float32Array(decode(s)));
  });
  const rest = new Float32Array([1,0,0,0,1,0,0,0,1,0,0,0]);
  function pose(part, frame) {
    if (livePose) return livePose(part,frame) ?? rest;
    const track = tracks.get(part);
    if (!track || !frame) return rest;
    const start = 12 * Math.min(frame,scene.motion.frames-1);
    return track.subarray(start,start+12);
  }
  // For a rotating, asymmetric part the center of its posed AABB can move
  // relative to the transformed rest center. Match native tracking exactly.
  function center(part, frame) {
    const m = pose(part,frame);
    if (m === rest) return part.center;
    const lo = [Infinity,Infinity,Infinity], hi = [-Infinity,-Infinity,-Infinity];
    for (let i=part.start; i<part.start+part.count; ++i) {
      const j = indices[i]*8;
      for (let k=0; k<3; ++k) {
        const v = vertices[j]*m[k]+vertices[j+1]*m[k+3]+vertices[j+2]*m[k+6]+m[k+9];
        if (v < lo[k]) lo[k] = v;
        if (v > hi[k]) hi[k] = v;
      }
    }
    return lo.map((n,i) => (n+hi[i])/2);
  }
  // Bound depth along the viewing direction using transformed part boxes.
  function depth(view, frame) {
    const [a,b,c] = view.toward;
    const project = (m,i) => a*m[i]+b*m[i+1]+c*m[i+2];
    let far = 0;
    for (const part of scene.parts) {
      const m = pose(part,frame);
      let d = project(m,9)-project(view.focus,0), r = 0;
      for (let k=0; k<3; ++k) {
        const v = project(m,3*k);
        d += v*part.center[k];
        r += Math.abs(v)*part.half[k];
      }
      far = Math.max(far,Math.abs(d)+r);
    }
    return far*1.01 + view.width*0.001;
  }
  return {vertices, indices, pose, center, depth};
}
