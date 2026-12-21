// These timings belong only to the two measured plans. They are read-only,
// and disappear with the clearance evidence on an edit or external import.
function schedulePanel(schedule,original,scheduled) {
  const {payloads,frames,fps,delayFrames,baselineConflicts}=schedule;
  const first=baselineConflicts.slice().sort((a,b) => a.frame-b.frame)[0];
  const waits=payloads.flatMap(p => p.waits.map(w => ({...w,id:p.id})))
    .sort((a,b) => a.startFrame-b.startFrame);
  const seconds=frames => +(frames/fps).toFixed(3)+' s';
  const pct=t => 100*t/frames+'%';
  const cursor=() => motion.state.time*fps;
  const panel=$('schedule');
  const make=(tag,text) => {
    const el=document.createElement(tag);
    if (text!=null) el.textContent=text;
    return el;
  };
  const owner=new Map();
  for (const p of payloads) for (const name of p.parts) owner.set('part:'+name,p.id);
  const group=parts => owner.get(parts[0]) ?? 'Stationary';
  const labels=original.checks.map(c => group(c.a)+' ↔ '+group(c.b));
  $('track').classList.add('payloads');
  $('original').textContent='Together';
  $('alternative').textContent='Scheduled';
  if (first) {
    $('original').classList.add('failed');
    $('original').title='Simultaneous start · Swept boxes conflict';
    $('firstConflict').title=first.a+' ↔ '+first.b;
    $('firstConflict').onclick=() => {
      const menu=$('track');
      menu.selectedIndex=original.checks.findIndex(c =>
        c.a.includes('part:'+first.a) && c.b.includes('part:'+first.b));
      menu.onchange();
      seek(first.frame/fps);
    };
  }
  let selected;
  function activeWait() {
    const t=cursor();
    if (selected && t>=selected.startFrame-1e-6 && t<=selected.endFrame+1e-6) return selected;
    return waits.find(w => w.startFrame-1e-6<=t && t<w.endFrame-1e-6) ??
      waits.find(w => w.startFrame>t) ?? waits[0];
  }
  $('nextWait').onclick=() => {
    selected=waits[(waits.indexOf(selected)+1)%waits.length];
    seek(selected.startFrame/fps);
  };
  $('releaseWait').onclick=() => seek(activeWait().endFrame/fps);

  function row(p,coordinated) {
    const line=make('div');
    const label=make('button',p.id);
    label.className='plain';
    label.title='Select '+p.id;
    label.onclick=() => update(() => motion.select(p.parts[0]));
    const bar=make('div'), status=make('span');
    const end=coordinated ? p.finishFrame : p.travelFrames;
    const finish=make('button','Arrive '+seconds(end));
    finish.title='Seek to '+p.id+' arrival';
    finish.className='plain';
    finish.onclick=() => seek(end/fps);
    line.append(label,status,bar,finish);
    const segments=[];
    let at=0;
    function span(to,color) {
      if (to>at) segments.push(color+' '+pct(at)+' '+pct(to));
      at=to;
    }
    if (coordinated) for (const w of p.waits) {
      span(w.startFrame,'#65cebc');
      span(w.endFrame,'#ffab70');
    }
    span(end,'#65cebc');
    span(frames,'#4c545d');
    bar.style.background=segments.length===1 ? '#65cebc' : 'linear-gradient(to right,'+segments.join(',')+')';
    const scrub=make('input');
    Object.assign(scrub,{type:'range',min:0,max:frames,step:1});
    scrub.setAttribute('aria-label','Seek on '+p.id+' path');
    scrub.oninput=() => seek(scrub.valueAsNumber/fps);
    bar.append(scrub);
    bar.title='Travel in green · Waiting in orange · Arrived in grey';
    return {line,paint(t) {
      const waiting=coordinated && p.waits.some(w => w.startFrame<=t && w.endFrame>t);
      status.textContent=t>=end ? 'Arrived' : waiting ? 'Waiting' : 'Moving';
      status.className=t>=end ? '' : waiting ? 'waiting' : 'moving';
      scrub.value=t;
      bar.style.setProperty('--at',pct(t));
    }};
  }
  let displayed,rows;
  function render() {
    const plan=motion.state.plan;
    const coordinated=plan===scheduled;
    panel.hidden=!coordinated && plan!==original;
    if (panel.hidden) return;
    if (plan!==displayed) {
      displayed=plan;
      rows=payloads.map(p => row(p,coordinated));
      $('scheduleRows').replaceChildren(...rows.map(r => r.line));
      $('nextWait').hidden=$('releaseWait').hidden=!coordinated || !waits.length;
      $('firstConflict').hidden=coordinated || !first;
      const summary=$('timingResult');
      summary.classList.toggle('blocked',!coordinated && !!first);
      summary.textContent=coordinated ? seconds(frames)+' · '+delayFrames+' added frames' :
        first ? 'Swept boxes conflict at '+seconds(first.frame) : 'No swept conflicts';
    }
    for (const r of rows) r.paint(+cursor().toFixed(7));
    if (coordinated && waits.length) {
      const w=activeWait();
      $('releaseWait').textContent='Resume at '+seconds(w.endFrame);
      $('releaseWait').title=w.id+' waits '+seconds(w.endFrame-w.startFrame);
    }
  }
  if (waits.length) {
    const w=waits[0];
    motion.seek(Math.floor((w.startFrame+w.endFrame)/2)/fps);
  }
  return {render,labels};
}
