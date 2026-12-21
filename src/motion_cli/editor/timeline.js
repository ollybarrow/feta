let playing=0;
function pause() {
  cancelAnimationFrame(playing);
  playing=0;
  $('playIcon').setAttribute('d','M6 3v18l15-9Z');
  $('play').setAttribute('aria-label','Play');
}
function togglePlay() {
  if (playing) return pause();
  const start = performance.now();
  const {plan,time} = motion.state;
  viewport.pick(false);
  function tick(now) {
    const t = (time+(now-start)/1000)%plan.duration;
    const sample = analysisPanel?.snap(t) ?? Math.floor(t*plan.fps)/plan.fps;
    if (motion.state.time !== sample) seek(sample,false);
    playing = requestAnimationFrame(tick);
  }
  $('playIcon').setAttribute('d','M5 4h4v16H5zM15 4h4v16h-4z');
  $('play').setAttribute('aria-label','Pause');
  playing = requestAnimationFrame(tick);
}
function seek(t,stop=true) {
  if (stop) pause();
  motion.seek(t);
  viewport.paint();
  transport();
  showKey();
}
function step(dir) {
  const {time,plan:{fps}} = motion.state;
  const i = time*fps;
  seek((dir>0 ? Math.floor(i+1e-8)+1 : Math.ceil(i-1e-8)-1)/fps);
}
function transport() {
  const {time,plan} = motion.state;
  analysisPanel?.render();
  $('scrub').value = time;
  $('lanes').style.setProperty('--cursor',100*time/plan.duration+'%');
  $('clock').textContent = time.toFixed(3)+' s';
  $('frame').textContent = 'F '+Number((time*plan.fps).toFixed(2))+' / '+Math.ceil(plan.duration*plan.fps);
  $('prev').disabled = time === 0;
  $('next').disabled = time === plan.duration;
}

// Key values are normalized per lane. The diamonds mark exact authored times,
// including keys between frames. No DOM node per key on dense clips.
function curve(canvas,j,selected) {
  const w = canvas.clientWidth, h = canvas.clientHeight;
  if (!w || !h) return;
  canvas.width = 2*w;
  canvas.height = 2*h;
  const ctx=canvas.getContext('2d');
  ctx.scale(2,2);
  const keys = j.keys ?? [];
  if (!keys.length) {
    ctx.font='12px sans-serif';
    ctx.fillStyle='#adb2bb';
    ctx.fillText('Driven by '+j.drive.joint,12,h/2+4);
    return;
  }
  const values = keys.map(k => k[1]), lo=Math.min(...values), hi=Math.max(...values);
  const pts=keys.map(([t,v]) => [
    9+(w-18)*t/motion.state.plan.duration,
    hi===lo ? h/2 : h-9-(v-lo)*(h-18)/(hi-lo)
  ]);
  ctx.strokeStyle=selected ? '#ef885a' : '#637281';
  ctx.lineWidth=1.6;
  ctx.beginPath();
  ctx.moveTo(0,pts[0][1]);
  for (const [i,[x,y]] of pts.entries()) {
    if (i>0 && j.ease==='smooth') {
      const [prev,a]=pts[i-1], third=(x-prev)/3;
      ctx.bezierCurveTo(prev+third,a,x-third,y,x,y);
    } else ctx.lineTo(x,y);
  }
  ctx.lineTo(w,pts.at(-1)[1]);
  ctx.stroke();
  ctx.fillStyle=selected ? '#ff9566' : '#c3ceda';
  ctx.strokeStyle='#181b1f';
  for (const [x,y] of pts) {
    ctx.beginPath();
    ctx.moveTo(x,y-6); ctx.lineTo(x+6,y); ctx.lineTo(x,y+6); ctx.lineTo(x-6,y);
    ctx.closePath();
    ctx.fill(); ctx.stroke();
  }
}
function lanes() {
  const {plan,active} = motion.state;
  $('scrub').max=plan.duration;
  $('duration').value=plan.duration;
  $('fps').value=plan.fps;
  $('count').textContent=plan.joints.length+(plan.joints.length===1 ? ' joint' : ' joints');
  $('empty').hidden=plan.joints.length>0;
  const rows = plan.joints.map(j => {
    const row = document.createElement('div');
    row.className='lane';
    const button = document.createElement('button');
    button.className='plain';
    button.title=j.id;
    const name = document.createElement('span');
    name.textContent=j.id;
    button.append(name);
    button.onclick=() => update(() => motion.choose(j.id));
    button.setAttribute('aria-pressed',j.id===active);
    const track = document.createElement('div');
    const canvas=document.createElement('canvas');
    canvas.title='Click to seek · Drag a key to move it';
    canvas.onpointerdown=e => grab(e,canvas,j);
    track.append(canvas);
    row.append(button,track);
    return row;
  });
  $('lanes').replaceChildren(...rows);
  $('lanes').querySelectorAll('canvas').forEach((canvas,i) =>
    curve(canvas,plan.joints[i],plan.joints[i].id===active));
  transport();
}
function grab(e,canvas,j) {
  if (e.button || !e.isPrimary) return;
  const rect=canvas.getBoundingClientRect(), {duration,fps}=motion.state.plan;
  const time=x => duration*Math.min(1,Math.max(0,(x-rect.left-9)/(rect.width-18)));
  const t=time(e.clientX);
  const keys=j.keys ?? [];
  let nearest=-1, threshold=9*duration/(rect.width-18);
  for (const [i,[s]] of keys.entries()) {
    if (Math.abs(s-t)<threshold) { threshold=Math.abs(s-t); nearest=i; }
  }
  const container=$('lanes');
  container.setPointerCapture(e.pointerId);
  const token={};
  const snap = x => Math.min(duration,Math.round(time(x)*fps)/fps);
  update(() => {
    motion.choose(j.id);
    motion.seek(nearest<0 ? snap(e.clientX) : keys[nearest][0]);
  });
  container.onpointermove=event => {
    if (event.pointerId!==e.pointerId || Math.abs(event.clientX-e.clientX)<2 && !token.moved) return;
    token.moved=true;
    const next = event.shiftKey ? time(event.clientX) : snap(event.clientX);
    if (nearest<0) seek(next);
    else if (motion.state.active===j.id) update(() => motion.move(nearest,next,token));
  };
  container.onlostpointercapture=() => {container.onpointermove=null;};
}
function bindTimeline() {
  $('play').onclick=togglePlay;
  $('prev').onclick=() => step(-1);
  $('next').onclick=() => step(1);
  $('scrub').oninput=() => {
    const t=$('scrub').valueAsNumber;
    seek(analysisPanel?.snap(t) ?? t);
  };
  $('duration').onchange=() => update(() => motion.stretch($('duration').valueAsNumber));
  $('fps').onchange=() => update(() => motion.edit((j,s,p) => { p.fps=$('fps').valueAsNumber; }));
  new ResizeObserver(lanes).observe($('lanes'));
}
