// Only the immutable, measured plans carry evidence. An edit or external
// import always creates a fresh object. Undo restores the original reference.
function createReview(original,{report,alternative,schedule,goals,timing:profile}) {
  const chart=$('clearanceChart'), menu=$('track');
  const results=new Map([[original,report]]);
  const mm=x => +(1000*x).toPrecision(4)+' mm';
  const seconds=t => +t.toFixed(5)+' s';
  const data=() => results.get(motion.state.plan);
  const track=() => data()?.tracks[menu.selectedIndex];
  function index() {
    const {times}=data(), {time}=motion.state;
    const i=nearestSample(times,time);
    return times[i]===time ? i : -1;
  }
  const current=() => track()?.samples[index()];
  const planned=() => motion.state.plan===alternative?.plan;
  const stops=goals && goalPanel(goals,data,planned);
  const rates=profile && jointTimingPanel(profile,planned);
  function mark(project) {
    stops?.mark(project);
    const hit=current(), svg=$('witness');
    svg.style.display=hit ? '' : 'none';
    if (!hit) return;
    const [a,b]=hit.points.map(project);
    svg.style.color=hit.pass ? '#79ffe0' : '#ff775c';
    $('bridge').setAttribute('d','M'+a+'L'+b);
    const middle=a.map((x,i) => (x+b[i])/2);
    for (const [id,p] of [['pinA',a],['pinB',b],['halo',middle],['reticle',middle]])
      $(id).setAttribute('transform','translate('+p+')');
  }
  function snap(t) {
    const r=data();
    if (r) return r.times[nearestSample(r.times,t)];
  }
  function jump(dir) {
    const {times}=data(), {violations:runs}=track(), t=motion.state.time;
    const v=dir>0 ? runs.find(v => times[v.worst]>t) ?? runs[0] :
      runs.findLast(v => times[v.worst]<t) ?? runs.at(-1);
    seek(times[v.worst]);
  }
  let displayed,timing;
  function render() {
    timing?.render();
    rates?.render();
    stops?.render();
    const r=data(), tr=track();
    $('stale').hidden=!!r;
    $('overall').hidden=$('measurements').hidden=$('reading').hidden=$('required').hidden=!r;
    menu.hidden=!r || r.tracks.length===1;
    $('original').setAttribute('aria-pressed',motion.state.plan===original);
    $('alternative').setAttribute('aria-pressed',motion.state.plan===alternative?.plan);
    if (!r) return;
    if (displayed!==r) {
      displayed=r;
      for (const [n,t] of r.tracks.entries())
        menu.options[n].text=(timing?.labels[t.checkIndex] ?? 'Check '+(t.checkIndex+1))+
          (t.pass ? ' · Pass' : ' · Fail');
    }
    const {times,sampleCount}=r, {violations:runs,closestIndex:best}=tr;
    const i=index(), hit=tr.samples[i];
    const gap=i<0 ? 'Between samples' : !hit ? '> '+mm(tr.probe) :
      hit.distance===0 ? 'Contact' : mm(hit.distance)+(hit.pass ? ' clear' : ' low');
    $('reading').classList.toggle('failed',hit?.pass===false);
    $('gap').textContent=gap;
    $('pair').textContent=hit ? hit.a+'  ↔  '+hit.b : i<0 ? 'Select a chart point' : 'Beyond probe';
    $('required').textContent='Minimum '+mm(tr.min);
    $('overall').hidden=r.tracks.length<2;
    $('overall').textContent=r.clearancePass ? 'All sampled clearances pass' :
      r.tracks.filter(t => !t.pass).length+' of '+r.tracks.length+' clearance checks failed';
    $('overall').classList.toggle('failed',!r.clearancePass);
    $('density').textContent=sampleCount+' samples';
    $('verdict').classList.toggle('failed',!tr.pass);
    $('verdict').textContent=tr.pass ? 'Sampled pass' : runs.length+(runs.length===1 ? ' violation' : ' violations');
    $('closest').disabled=best===null;
    $('focus').disabled=!hit;
    $('before').hidden=$('after').hidden=!runs.length;
    const v=runs.find(v => v.first<=i && i<=v.last);
    $('interval').textContent=v ? seconds(times[v.first])+(v.first===v.last ? '' : ' – '+seconds(times[v.last])) :
      runs.length ? 'Jump to violation' : best===null ? 'All beyond probe' : 'Closest '+mm(tr.samples[best].distance);
    chart.setAttribute('aria-valuemax',times.length-1);
    chart.setAttribute('aria-valuenow',nearestSample(times,motion.state.time));
    chart.setAttribute('aria-valuetext',seconds(motion.state.time)+' · '+gap);
    drawClearance(chart,r,tr,i);
  }
  function bind(id,plan,measured) {
    const button=$(id);
    button.hidden=false;
    button.title=plan.name+' · '+(measured.clearancePass ? 'Sampled pass' : 'Clearance failed');
    button.classList.toggle('failed',!measured.clearancePass);
    button.onclick=() => update(() => {
      const {time,plan:before}=motion.state;
      const leg=profile && data() && profile.legs.find(l => time===(planned() ? l.end : l.requestedEnd));
      const target=leg ? plan===original ? leg.requestedEnd : leg.end : measured.duration*time/before.duration;
      if (before!==plan) motion.load(plan);
      motion.seek(measured.times[nearestSample(measured.times,target)]);
    });
  }
  bind('original',original,report);
  if (alternative) {
    results.set(alternative.plan,alternative.report);
    bind('alternative',alternative.plan,alternative.report);
  }
  for (const tr of report.tracks) menu.add(new Option('Check '+(tr.checkIndex+1)));
  function selectCheck() {
    const r=data(), tr=track();
    const check=motion.state.plan.checks[tr.checkIndex];
    menu.title=check.a.join(', ')+' ↔ '+check.b.join(', ');
    motion.seek(r.times[tr.closestIndex ?? 0]);
  }
  menu.selectedIndex=Math.max(0,report.tracks.findIndex(t => !t.pass));
  menu.onchange=() => update(selectCheck);
  $('closest').onclick=() => seek(data().times[track().closestIndex]);
  $('focus').onclick=() => { pause(); viewport.zoom(current()); };
  $('before').onclick=() => jump(-1);
  $('after').onclick=() => jump(1);
  const scrub=e => {
    const r=data();
    if (r) seek(r.times[nearestSample(r.times,chartTime(chart,r,e.clientX))]);
  };
  chart.onpointerdown=e => {
    if (e.button || !e.isPrimary) return;
    chart.setPointerCapture(e.pointerId);
    scrub(e);
  };
  chart.onpointermove=e => { if (chart.hasPointerCapture(e.pointerId)) scrub(e); };
  chart.onkeydown=e => {
    const {times}=data(), i=nearestSample(times,motion.state.time);
    const j={ArrowRight:i+1,ArrowLeft:i-1,ArrowUp:i+1,ArrowDown:i-1,Home:0,End:times.length-1}[e.key];
    if (j===undefined) return;
    e.preventDefault();
    e.stopPropagation();
    seek(times[Math.max(0,Math.min(j,times.length-1))]);
  };
  selectCheck();
  const title=schedule ? 'Motion coordination' : profile ? 'Joint timing' : 'Clearance review';
  document.title='Feta · '+title;
  document.querySelector('h1').textContent=title;
  if (schedule) {
    timing=schedulePanel(schedule,original,alternative.plan);
    $('stale').textContent='Motion edited. Export and recheck clearance. Rerun coordinate-motion on the request to recompute timing.';
  }
  if (goals) $('stale').textContent='Motion edited. Rerun route-joints to check goals and clearance.';
  if (profile) $('stale').textContent='Motion edited. Rerun route-joints to check timing and clearance.';
  $('review').hidden=false;
  new ResizeObserver(render).observe(chart);
  return {render,current,mark,snap,stops};
}
