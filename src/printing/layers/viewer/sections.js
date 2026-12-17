'use strict';
const el = id => document.getElementById(id);
const cfg = JSON.parse(el('config').textContent);
const {bed, parts, summary} = cfg;
const {min, max} = summary.bounds_mm;
const {size_mm: size, layers, layer_mm: step} = summary;
const fmt = (x, places=3) => Number(x.toFixed(places)).toString();
const canvas = el('plate'), ctx = canvas.getContext('2d');
let layer = 1, playing = false, timer, orbiting=false, renderer;

// Decode once in fixed-size chunks. Use local views over one backing store.
function unpack() {
  const text = el('mesh').textContent;
  const bytes = new Uint8Array(text.length / 4 * 3 - (text.endsWith('==') ? 2 : text.endsWith('=') ? 1 : 0));
  for (let i = 0; i < text.length; i += 1048576) {
    const block = atob(text.slice(i,i+1048576));
    for (let j=0; j<block.length; j++) bytes[i/4*3+j] = block.charCodeAt(j);
  }
  el('mesh').remove();
  if (new Uint8Array(new Uint32Array([1]).buffer)[0] !== 1) {
    const view = new DataView(bytes.buffer);
    for (let i=0; i<bytes.length; i+=4) view.setUint32(i,view.getUint32(i,true),false);
  }
  let offset = 0;
  for (const p of parts) {
    p.xyz = new Float32Array(bytes.buffer,offset,p.vertices*3);
    offset += p.xyz.byteLength;
    p.faces = new Uint32Array(bytes.buffer,offset,p.indices);
    offset += p.faces.byteLength;
  }
}

// Use a half-open plane convention at vertices. Always interpolate an
// intersected edge from low to high so neighbouring faces agree exactly.
function section(p, z) {
  if (p.lo>z || p.hi<=z) return null;
  const v=p.xyz, f=p.faces, raw=new Path2D();
  let links=new Map(), segments=0;
  function point(i,j) {
    if (v[i+2]>z) [i,j]=[j,i];
    const t=(z-v[i+2])/(v[j+2]-v[i+2]);
    return [v[i]+t*(v[j]-v[i]),v[i+1]+t*(v[j+1]-v[i+1])];
  }
  function link(xy) {
    const key = xy.join(',');
    let n=links.get(key);
    if (!n) { n={xy,adj:[]}; links.set(key,n); }
    return n;
  }
  for (let i=0; i<f.length; i+=3) {
    const a=f[i]*3,b=f[i+1]*3,c=f[i+2]*3;
    const side=(v[a+2]>z)|((v[b+2]>z)<<1)|((v[c+2]>z)<<2);
    if (side===0 || side===7) continue;
    let u,w;
    if (side===1 || side===6) { u=point(a,b); w=point(a,c); }
    else if (side===2 || side===5) { u=point(b,a); w=point(b,c); }
    else { u=point(c,a); w=point(c,b); }
    if (u[0]===w[0] && u[1]===w[1]) continue;
    raw.moveTo(...u); raw.lineTo(...w);
    // Avoid unbounded graph construction on very dense planes. All segments
    // remain visible even when filling is skipped.
    if (++segments>60000) links=null;
    if (links) {
      const x=link(u),y=link(w);
      x.adj.push(y); y.adj.push(x);
    }
  }
  if (!segments) return null;
  if (!links) return {path:raw,note:'Dense section'};
  for (const n of links.values()) {
    if (n.adj.length!==2) return {path:raw,note:'Open or branching section'};
  }
  const path=new Path2D();
  for (const start of links.values()) {
    if (start.seen) continue;
    let prev=null,cur=start;
    path.moveTo(...start.xy);
    do {
      cur.seen=true;
      const next=cur.adj[0]===prev ? cur.adj[1] : cur.adj[0];
      prev=cur; cur=next;
      path.lineTo(...cur.xy);
    } while (cur!==start);
    path.closePath();
  }
  return {path};
}
