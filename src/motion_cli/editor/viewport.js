// After GPU picking identifies a mesh, recover rest coordinates by projecting
// its triangles and interpolating the closest hit in this orthographic view.
function surfacePoint(geometry,part,pose,view,aspect,hit) {
  const m = geometry.pose(part,pose);
  const {vertices,indices} = geometry;
  const at = i => {
    const k = indices[i]*8;
    const p = vertices.subarray(k,k+3);
    const d = view.focus.map((n,j) => m[j]*p[0]+m[3+j]*p[1]+m[6+j]*p[2]+m[9+j]-n);
    const dot = v => d[0]*v[0]+d[1]*v[1]+d[2]*v[2];
    return {p,x:dot(view.right)/view.width+.5,y:.5-dot(view.up)*aspect/view.width,z:dot(view.toward)};
  };
  const area = (a,b,c) => (b.x-a.x)*(c.y-a.y)-(b.y-a.y)*(c.x-a.x);
  let best = -Infinity, point;
  for (let i=part.start; i<part.start+part.count; i+=3) {
    const a = at(i), b = at(i+1), c = at(i+2), twice = area(a,b,c);
    if (Math.abs(twice)<1e-16) continue;
    const u = area(hit,b,c)/twice, v = area(a,hit,c)/twice, w = 1-u-v;
    if (Math.min(u,v,w)<-1e-6) continue;
    const z = u*a.z+v*b.z+w*c.z;
    if (z<=best) continue;
    best = z;
    point = [0,1,2].map(j => u*a.p[j]+v*b.p[j]+w*c.p[j]);
  }
  if (!point) throw Error('Pick a point inside a visible face.');
  return point;
}

function makeViewport(scene,motion,panel) {
  const canvas = $('image');
  const geometry = createGeometry(scene,(part,pose) => pose.get(motion.state.owners.get(part.name))?.matrix);
  const draw = createRenderer(canvas,scene,geometry);
  const trail = createTrail(motion);
  let yaw=-23, pitch=32, focus=scene.center, width, drag, guides=!panel, picking=false;
  if (panel) $('overlays').setAttribute('aria-pressed',false);
  const size = Math.max(...scene.half)*2;
  const dot = (a,b) => a.reduce((sum,v,i) => sum+v*b[i],0);
  function camera() {
    const a=yaw*Math.PI/180, b=pitch*Math.PI/180;
    const sy=Math.sin(a), cy=Math.cos(a), sp=Math.sin(b), cp=Math.cos(b);
    return {focus,width,right:[cy,0,-sy],up:[-sy*sp,cp,-cy*sp],toward:[sy*cp,sp,cy*cp]};
  }
  function sample() {
    const {rig,time,part,active,owners} = motion.state;
    const pair = panel?.current();
    const highlight = guides || pair ? mesh => {
      if (pair && (mesh.name===pair.a || mesh.name===pair.b)) return .38;
      if (!guides) return 0;
      if (mesh.name === part) return .42;
      return active && owners.get(mesh.name) === active ? .17 : 0;
    } : null;
    return {view:camera(),frame:rig.pose(time),aspect:canvas.width/canvas.height,highlight};
  }
  function fit() {
    const {view,frame,aspect} = sample();
    // Frame the current assembly and the tracked part along the visible trail.
    const axes = [view.right,view.up,view.toward];
    const lo = [Infinity,Infinity,Infinity], hi = [-Infinity,-Infinity,-Infinity];
    function include(center,half,m) {
      axes.forEach((axis,i) => {
        const c=dot(axis,center);
        let r=0;
        for (let k=0;k<3;k++) r+=Math.abs(half[k]*dot(axis,m.subarray(3*k)));
        lo[i] = Math.min(lo[i],c-r);
        hi[i] = Math.max(hi[i],c+r);
      });
    }
    for (const part of scene.parts) {
      const m = geometry.pose(part,frame);
      include(transformed(part.center,m),part.half,m);
    }
    for (const {target} of panel?.stops?.visible() ?? []) {
      axes.forEach((axis,i) => {
        const p=dot(axis,target);
        lo[i]=Math.min(lo[i],p);
        hi[i]=Math.max(hi[i],p);
      });
    }
    if (guides && motion.joint) {
      const {mesh,samples} = trail.trace();
      for (const {point,matrix} of samples) include(point,mesh.half,matrix);
    }
    focus = [0,1,2].map(k => axes.reduce((sum,axis,i) => sum+axis[k]*(hi[i]+lo[i])/2,0));
    width = 1.18*Math.max(hi[0]-lo[0],(hi[1]-lo[1])*aspect,size*.001);
    paint();
  }
  function paint() {
    const shot = sample();
    draw(shot);
    const j = motion.joint;
    $('gizmo').style.display = guides && j ? '' : 'none';
    const {view,frame} = shot;
    const w = canvas.clientWidth, h = canvas.clientHeight, span=w/width;
    const project = point => {
      const d = point.map((n,k) => n-focus[k]);
      return [w/2+span*dot(view.right,d),h/2-span*dot(view.up,d)];
    };
    panel?.mark(project);
    if (!j || !guides) {
      if (!j) trail.pin();
      return;
    }
    const mesh = trail.draw(project,[yaw,pitch,...focus,width,w,h].join());
    const parent = frame.get(j.parent)?.matrix;
    const p = j.kind==='hinge' ? transformed(j.pivot,parent) :
      transformed(mesh.center,geometry.pose(mesh,frame));
    const axis = transformed(j.axis,parent,0);
    const line = t => project(p.map((v,i) => v+t*.12*width*axis[i]/Math.hypot(...axis)));
    const circle = (name,[x,y]) => { $(name).setAttribute('cx',x); $(name).setAttribute('cy',y); };
    $('line').setAttribute('d','M'+line(-1)+'L'+line(1));
    circle('tip',line(1));
    circle('pivot',project(p));
    $('resetTrace').disabled=!trail.anchor;
    $('traceDot').style.display=trail.anchor ? '' : 'none';
    if (trail.anchor) circle('traceDot',project(transformed(trail.anchor,geometry.pose(mesh,frame))));
  }
  function resize() {
    const ratio = Math.min(devicePixelRatio,2,2048/Math.max(1,canvas.clientWidth));
    const w = Math.max(1,Math.round(canvas.clientWidth*ratio));
    const h = Math.max(1,Math.round(canvas.clientHeight*ratio));
    if (w===canvas.width && h===canvas.height && width) return;
    canvas.width=w; canvas.height=h;
    if (!width) fit(); else paint();
  }
  function pick(enabled=false) {
    picking = enabled;
    $('prompt').hidden = !enabled;
    $('prompt').textContent=enabled==='trace' ? 'Pick a point on a moving part · Esc to cancel' :
      'Click the surface for the pivot · Esc to cancel';
    $('pick').setAttribute('aria-pressed',enabled==='pivot');
    $('trace').setAttribute('aria-pressed',enabled==='trace');
    canvas.style.cursor = enabled ? 'crosshair' : '';
  }
  canvas.onpointerdown = e => {
    if (drag || e.button !== 0) return;
    pause();
    drag = {id:e.pointerId,x:e.clientX,y:e.clientY,yaw,pitch,pan:e.shiftKey,view:camera()};
    canvas.setPointerCapture(e.pointerId);
  };
  canvas.onpointermove = e => {
    if (drag?.id !== e.pointerId) return;
    const dx = e.clientX-drag.x, dy = e.clientY-drag.y;
    if (!drag.moved && Math.hypot(dx,dy)<3) return;
    drag.moved = true;
    if (drag.pan) {
      const v = drag.view;
      focus = v.focus.map((n,i) => n+(-dx*v.right[i]+dy*v.up[i])*width/canvas.clientWidth);
    } else {
      yaw = drag.yaw-dx*200/canvas.clientWidth;
      pitch = Math.min(89.9,Math.max(-89.9,drag.pitch+dy*150/canvas.clientHeight));
    }
    paint();
  };
  canvas.onlostpointercapture = e => { if (drag?.id === e.pointerId) drag = undefined; };
  canvas.onpointerup = e => {
    if (drag?.id !== e.pointerId || drag.moved || drag.pan) return;
    const r = canvas.getBoundingClientRect(), shot = sample();
    const hit = {x:(e.clientX-r.left)/r.width,y:(e.clientY-r.top)/r.height};
    const part = draw(shot,null,hit);
    if (!part) return;
    if (picking==='trace') update(() => {
      if (!motion.state.owners.has(part.name)) throw Error('Choose a part assigned to a joint.');
      const point=surfacePoint(geometry,part,shot.frame,shot.view,shot.aspect,hit);
      motion.select(part.name);
      trail.pin(point);
    });
    else if (picking) update(() => motion.edit(j => {
      j.pivot = surfacePoint(geometry,part,shot.frame,shot.view,shot.aspect,hit);
    }));
    else update(() => motion.select(part.name));
  };
  canvas.addEventListener('wheel',e => {
    e.preventDefault();
    width = Math.min(50*size,Math.max(.001*size,width*Math.exp(.0015*e.deltaY*(e.deltaMode ? 16 : 1))));
    paint();
  },{passive:false});
  $('overlays').onclick = () => { guides = !guides; $('overlays').setAttribute('aria-pressed',guides); paint(); };
  $('fit').onclick = fit;
  $('pick').onclick = () => { pause(); pick(picking!=='pivot' && 'pivot'); };
  $('trace').onclick = () => {
    pause();
    if (!guides) $('overlays').onclick();
    pick(picking!=='trace' && 'trace');
  };
  $('resetTrace').onclick = () => update(() => trail.pin());
  resize();
  new ResizeObserver(resize).observe($('stage'));
  function zoom({points:[a,b],distance}) {
    focus=a.map((v,i) => (v+b[i])/2);
    width=Math.max(.26*size,distance*3)*Math.max(1,canvas.width/canvas.height);
    paint();
  }
  return {paint,pick,zoom,fit};
}
