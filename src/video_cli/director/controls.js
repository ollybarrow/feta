const round = n => Math.round(n*10000)/10000;
const clamp = (x,lo,hi) => Math.min(hi,Math.max(lo,x));
function inspect() {
  const {shot,key,index,cuts} = edit.state;
  const [yaw,pitch,zoom] = shot[key];
  const values = {yaw,pitch,zoom,ax:round(100*shot.anchor[0]),ay:round(100*shot.anchor[1]),
    duration:shot.frames,easing:shot.easing,focus:shot.focus ?? ''};
  for (const [id,value] of Object.entries(values)) $(id).value = value;
  for (const side of ['from','to']) {
    $(side).setAttribute('aria-pressed',key === side);
    $(side).querySelector('small').textContent = 'F '+(cuts[index]+(side === 'to' ? shot.frames-1 : 0));
  }
  $('to').disabled = shot.frames === 1;
  $('push').disabled = shot.from[2] >= 20;
  const studio = shot.background === 'studio';
  $('back').value = studio ? 'studio' : 'solid';
  $('color').disabled = studio;
  if (!studio) $('color').value = shot.background;
}
function change(apply,group) {
  update(() => edit.change(apply,group),!!group);
}
function keyChange(apply,group) {
  const {key} = edit.state;
  change((shot,_,target) => {
    apply(shot[key]);
    target.local = key === 'from' ? 0 : shot.frames-1;
  },group);
}
function focusPart(name) {
  change(shot => {
    if (name) shot.focus = name;
    else delete shot.focus;
    shot.from[2] = shot.to[2] = 1;
    shot.anchor = [.5,.5];
  });
}
function bindInspector() {
  for (const [name,part] of subjects) {
    if (part && name.trim()) $('focus').add(new Option(name,name));
  }
  document.querySelectorAll('aside input, aside select').forEach(el => {
    el.onfocus = pause;
    el.onkeydown = e => { if (e.key === 'Enter') el.blur(); };
  });
  for (const id of ['hold','push','orbit']) $(id).onclick = () => update(() => edit.move(id));
  $('focus').onchange = () => focusPart($('focus').value);
  $('reset').onclick = () => focusPart('');
  $('from').onclick = () => seek(edit.state.cuts[edit.state.index]);
  $('to').onclick = () => seek(edit.state.cuts[edit.state.index]+edit.state.shot.frames-1);
  ['yaw','pitch','zoom'].forEach((id,i) => {
    $(id).onchange = () => keyChange(pose => { pose[i] = $(id).valueAsNumber; });
  });
  ['ax','ay'].forEach((id,i) => {
    $(id).onchange = () => change(shot => { shot.anchor[i] = $(id).valueAsNumber/100; });
  });
  $('duration').onchange = () => change((shot,_,target) => {
    const end = shot.frames > 1 && target.local === shot.frames-1;
    shot.frames = $('duration').valueAsNumber;
    if (end) target.local = shot.frames-1;
  });
  $('easing').onchange = () => change(shot => { shot.easing = $('easing').value; });
  $('back').onchange = () => change(shot => {
    shot.background = $('back').value === 'studio' ? 'studio' : $('color').value;
  });
  $('color').onchange = () => change(shot => { shot.background = $('color').value; });
  $('grid').onclick = () => {
    $('guides').hidden = !$('guides').hidden;
    $('grid').setAttribute('aria-pressed',!$('guides').hidden);
  };
}

function bindViewport(canvas) {
  let drag, wheel, lastWheel = -Infinity;
  canvas.onpointerdown = e => {
    if (drag || e.button !== 0) return;
    pause();
    const {shot,key} = edit.state;
    drag = {id:e.pointerId, x:e.clientX, y:e.clientY, rect:canvas.getBoundingClientRect(),
      pose:shot[key], anchor:shot.anchor, pan:e.shiftKey};
    canvas.setPointerCapture(e.pointerId);
  };
  canvas.onpointermove = e => {
    if (drag?.id !== e.pointerId) return;
    const dx = e.clientX-drag.x, dy = e.clientY-drag.y;
    if (!drag.moved && Math.hypot(dx,dy)<3) return;
    drag.moved = true;
    const x = dx/drag.rect.width, y = dy/drag.rect.height;
    if (drag.pan) {
      change(shot => {
        shot.anchor = [x,y].map((v,i) => round(clamp(drag.anchor[i]+v,0,1)));
      },drag);
    } else {
      keyChange(pose => {
        pose[0] = round(clamp(drag.pose[0]-x*200,-3600,3600));
        pose[1] = round(clamp(drag.pose[1]+y*140,-89.9,89.9));
      },drag);
    }
  };
  canvas.onpointerup = e => {
    if (drag?.id !== e.pointerId) return;
    const {rect,moved,pan} = drag;
    drag = null;
    if (moved || pan) return;
    const hit = {x:(e.clientX-rect.left)/rect.width, y:(e.clientY-rect.top)/rect.height};
    const part = draw(sample(),null,hit);
    if (!part) return;
    if (!part.name.trim() || !subjects.get(part.name)) return report('Focus requires a unique part name.');
    focusPart(part.name);
  };
  canvas.onlostpointercapture = e => { if (drag?.id === e.pointerId) drag = null; };
  canvas.addEventListener('wheel',e => {
    e.preventDefault();
    if (drag) return;
    const {index,key} = edit.state;
    if (e.timeStamp-lastWheel>300 || wheel?.index !== index || wheel?.key !== key) wheel = {index,key};
    lastWheel = e.timeStamp;
    const scale = Math.exp(-clamp(e.deltaY*(e.deltaMode ? 16 : 1),-180,180)*.0015);
    keyChange(pose => { pose[2] = round(clamp(pose[2]*scale,.1,20)); },wheel);
  },{passive:false});
}
