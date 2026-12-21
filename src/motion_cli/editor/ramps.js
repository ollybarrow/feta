// The planned curves are analytic. The exported clip samples them on frame boundaries.
function speedPanel({payloads,frames,fps}) {
  const limited=payloads.filter(p => p.profile);
  if (!limited.length) return;
  const menu=$('rampPayload');
  for (const p of limited) menu.add(new Option(p.id,p.id));
  $('ramp').hidden=false;
  menu.onchange=() => update(() => motion.select(limited[menu.selectedIndex].parts[0]));
  function select(id) {
    const i=limited.findIndex(p => p.id===id);
    if (i>=0) menu.selectedIndex=i;
  }
  const fmt=x => String(+x.toPrecision(4));
  const at=t => 100*t/frames;
  // d/du of 10u³ − 15u⁴ + 6u⁵, divided by the peak 15/8.
  const rate=u => 16*u*u*(1-u)*(1-u);
  const change=u => 32*u*(1-u)*(1-2*u);
  const make=(name,text) => {
    const el=document.createElement(name);
    if (text!=null) el.textContent=text;
    return el;
  };
  function row(legs,limits,isTurn) {
    const channel=isTurn ? 'peakAngularSpeed' : 'peakSpeed';
    const cap=isTurn ? limits.angularSpeed : limits.speed;
    const accel=isTurn ? limits.angularAcceleration : limits.acceleration;
    const unit=isTurn ? '°/s' : ' m/s';
    const line=make('div');
    const plot=make('div');
    const svg=document.createElementNS('http://www.w3.org/2000/svg','svg');
    svg.setAttribute('viewBox','0 0 100 100');
    svg.setAttribute('preserveAspectRatio','none');
    const curve=document.createElementNS(svg.namespaceURI,'path');
    const peak=Math.max(...legs.map(leg => leg[channel]));
    const height=v => 92-80*v/peak;
    let d='M0 92';
    for (const leg of legs) {
      for (let i=0;i<=32;i++) {
        const u=i/32;
        d+=' L'+at(leg.start+leg.frames*u)+' '+height(leg[channel]*rate(u));
      }
    }
    curve.setAttribute('d',d+' L100 92');
    curve.setAttribute('vector-effect','non-scaling-stroke');
    svg.append(curve);
    const scrub=make('input');
    Object.assign(scrub,{type:'range',min:0,max:frames,step:1});
    scrub.setAttribute('aria-label',isTurn ? 'Seek on angular speed' : 'Seek on linear speed');
    scrub.oninput=() => seek(scrub.valueAsNumber/fps);
    plot.title='Planned peak '+fmt(peak)+unit+' · Drag to seek';
    plot.append(svg,scrub);
    const readout=(name,max,suffix) => {
      const el=make('div'), value=make('strong');
      el.append(make('span',name),value,make('span','Limit '+fmt(max)+suffix));
      line.append(el);
      return n => { value.textContent=fmt(n)+suffix; };
    };
    line.append(plot);
    const speed=readout(isTurn ? 'Angular speed' : 'Linear speed',cap,unit);
    const acceleration=readout('Acceleration',accel,unit+'²');
    return {line,paint(leg,u,t) {
      const v=leg ? leg[channel]*rate(u) : 0;
      speed(v);
      acceleration(leg ? leg[channel]*change(u)*fps/leg.frames : 0);
      plot.style.setProperty('--at',at(t)+'%');
      plot.style.setProperty('--height',height(v)+'%');
      scrub.value=t;
    }};
  }
  let displayed,mode,legs,rows;
  function render(coordinated,t) {
    const p=limited[menu.selectedIndex];
    if (p!==displayed || mode!==coordinated) {
      displayed=p;
      mode=coordinated;
      const {profile}=p;
      let travel=0;
      // Waits only occur between legs. Use arrival times to locate starts.
      legs=profile.legs.map((leg,i) => {
        travel+=leg.frames;
        const end=coordinated ? p.arrivals[i] : travel;
        return {...leg,start:end-leg.frames,end};
      });
      rows=[];
      if (legs.some(l => l.distance)) rows.push(row(legs,profile.limits,false));
      if (legs.some(l => l.degrees)) rows.push(row(legs,profile.limits,true));
      $('rampRows').replaceChildren(...rows.map(r => r.line));
    }
    const leg=legs.find(l => l.start<=t && t<l.end);
    const u=leg ? (t-leg.start)/leg.frames : 0;
    const phase=leg ? u<.5 ? 'Accelerating' : u===.5 ? 'Peak speed' : 'Braking' :
      t>=legs.at(-1).end ? 'Arrived' : 'Waiting';
    $('rampPhase').textContent=phase;
    $('rampPhase').classList.toggle('slow',phase==='Braking' || phase==='Waiting');
    for (const r of rows) r.paint(leg,u,t);
  }
  return {select,render};
}
