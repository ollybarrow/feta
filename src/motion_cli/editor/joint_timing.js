// The two plots use the analytic smoothstep profile. The 3D view plays
// the baked samples. At a shared key show acceleration on the outgoing leg.
function jointTimingPanel({duration,requestedDuration,times,joints,legs},planned) {
  const panel=$('jointTiming'), menu=$('rateJoint'), arrivals=$('arrival');
  const seconds=t => +t.toFixed(5);
  const span=(a,b) => (a===b ? '' : seconds(a)+' → ')+seconds(b)+' s';
  const x=t => 100*t/duration;
  $('jointDuration').textContent=span(requestedDuration,duration);
  $('jointDuration').title='Requested '+seconds(requestedDuration)+' s · Planned '+seconds(duration)+' s';
  for (const j of joints) menu.add(new Option(j.id,j.id));
  menu.onchange=() => update(() => motion.choose(menu.value));
  for (const [i,leg] of legs.entries()) {
    const text='Leg '+(i+1)+' · '+span(leg.requestedEnd,leg.end);
    const entry=new Option(text,i);
    entry.title=text+' · '+(leg.limiter ? 'Longest segment limited by '+leg.limiter+' '+leg.constraint : 'Hold');
    arrivals.add(entry);
  }
  arrivals.onchange=() => seek(legs[arrivals.selectedIndex].end);
  const go=document.createElement('button');
  go.textContent='Go';
  go.title='Jump to the selected arrival';
  go.onclick=arrivals.onchange;
  $('jointLimits').append(go);
  const label=n => String(+n.toPrecision(4));
  function make(tag,text) {
    const el=document.createElement(tag);
    if (text) el.textContent=text;
    return el;
  }
  function plot(accel) {
    const row=make('div'), header=make('div'), name=accel ? 'Acceleration' : 'Speed';
    const live=make('strong'), peak=make('button'), limit=make('span');
    header.append(make('span',name),live,peak,limit);
    const chart=make('div');
    const svg=document.createElementNS('http://www.w3.org/2000/svg','svg');
    svg.setAttribute('viewBox','0 0 100 100');
    svg.setAttribute('preserveAspectRatio','none');
    const path=document.createElementNS(svg.namespaceURI,'path');
    path.setAttribute('vector-effect','non-scaling-stroke');
    svg.append(path);
    const scrub=make('input');
    Object.assign(scrub,{type:'range',min:0,max:duration,step:'any'});
    scrub.setAttribute('aria-label','Seek on planned '+name.toLowerCase());
    scrub.oninput=() => seek(scrub.valueAsNumber);
    chart.title='Planned magnitude · Dashed line marks the limit · Drag to seek';
    chart.append(svg,scrub);
    row.className='jointRate';
    row.append(header,chart);
    panel.append(row);
    let displayed,unit,cap,peaks;
    const y=v => 94-83*(v/cap);
    function redraw(j) {
      displayed=j;
      unit=(j.kind==='hinge' ? '°/s' : ' m/s')+(accel ? '²' : '');
      cap=accel ? j.acceleration : j.speed;
      const best=accel ? j.peakAcceleration : j.peakSpeed;
      peak.textContent='Peak '+label(best)+unit;
      peak.setAttribute('aria-label','Seek peak '+name.toLowerCase()+' '+label(best)+unit);
      limit.textContent='Limit '+label(cap)+unit;
      let line='M0 94', when=0, biggest=0;
      peaks=times.slice(1).map((end,i) => {
        const start=times[i], dt=end-start, mid=(start+end)/2;
        const delta=Math.abs(j.values[i+1]-j.values[i]);
        const value=accel ? 6*delta/(dt*dt) : 1.5*delta/dt;
        if (value>biggest) {
          biggest=value;
          when=accel ? start : mid;
        }
        // A quadratic Bezier reaches half its control height at the midpoint.
        line+=accel ? ' L'+x(start)+' '+y(value)+' L'+x(mid)+' 94 L'+x(end)+' '+y(value)
          : ' Q'+x(mid)+' '+y(2*value)+' '+x(end)+' 94';
        return value;
      });
      path.setAttribute('d',line+' L100 94 Z');
      peak.title='Jump to peak '+name.toLowerCase()+' at '+seconds(when)+' s';
      peak.disabled=!biggest;
      peak.onclick=() => seek(when);
    }
    return (joint,t,i,u) => {
      if (joint!==displayed) redraw(joint);
      const v=peaks[i]*(accel ? Math.abs(1-2*u) : 4*u*(1-u));
      live.textContent=label(v)+unit;
      chart.style.setProperty('--x',x(t)+'%');
      chart.style.setProperty('--y',y(v)+'%');
      scrub.value=t;
      scrub.setAttribute('aria-valuetext',seconds(t)+' s · '+live.textContent);
    };
  }
  const speed=plot(false), acceleration=plot(true);
  function render() {
    panel.hidden=!planned();
    if (panel.hidden) return;
    const {active,time:t}=motion.state;
    const j=joints.find(j => j.id===active) ?? joints[menu.selectedIndex];
    menu.value=j.id;
    const leg=legs.findIndex(l => t<=l.end);
    arrivals.selectedIndex=leg;
    arrivals.title=arrivals.options[leg].title;
    let i=nearestSample(times,t);
    if (times[i]>t || i===times.length-1) i--;
    const u=(t-times[i])/(times[i+1]-times[i]);
    speed(j,t,i,u);
    acceleration(j,t,i,u);
  }
  return {render};
}
