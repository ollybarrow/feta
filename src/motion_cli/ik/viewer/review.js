function reviewMotion(project,$) {
  const {scene,plan,seed,report}=project;
  const {samples,controls,part,point,tolerance}=report;
  const owners=new Map(),kinds=new Map();
  for (const j of plan.joints) {
    for (const name of j.parts) owners.set(name.slice(5),j.id);
    kinds.set(j.id,j.kind);
  }
  const geometry=createGeometry(scene,(node,pose) => pose.get(owners.get(node.name))?.matrix);
  const seedRig=compileRig(seed);
  const seedSamples=samples.map(({time,target}) => {
    const m=seedRig.pose(time).get(owners.get(part)).matrix;
    const actual=[0,1,2].map(i => m[i]*point[0]+m[i+3]*point[1]+m[i+6]*point[2]+m[i+9]);
    return {actual,error:Math.hypot(...actual.map((x,i) => x-target[i]))};
  });
  const tracks={seed:{rig:seedRig,samples:seedSamples},solved:{rig:compileRig(plan),samples}};
  for (const t of Object.values(tracks)) {
    t.worst=t.samples.reduce((j,s,i) => s.error>t.samples[j].error ? i : j,0);
  }
  const label=(id,text) => { $(id).textContent=text; };
  const seconds=t => t.toFixed(3)+' s';
  const mm=x => Number((x*1000).toPrecision(5))+' mm';
  const gap=x => x>0 && x<1e-6 && tolerance>=1e-6 ? '<0.001 mm' : mm(x);
  const decimal=n => String(Number(n.toFixed(3)));
  const value=(id,n) => kinds.get(id)==='hinge' ? decimal(n)+'°' : mm(n);
  function element(parent,tag,text) {
    const node=document.createElement(tag);
    node.textContent=text;
    parent.append(node);
    return node;
  }
  const joints=controls.map(id => {
    element($('values'),'dt',id);
    return element($('values'),'dd','');
  });
  const rows=['X','Y','Z'].map(axis => {
    const tr=element($('coordinates'),'tr','');
    element(tr,'th',axis);
    return [element(tr,'td',''),element(tr,'td','')];
  });
  const time=$('time'),play=$('play'),waypoints=$('waypoints');
  const last=samples.length-1;
  time.max=last;
  label('name',plan.name);
  $('name').title=plan.name;
  label('part',part);
  label('tolerance',mm(tolerance));
  label('duration',seconds(plan.duration));
  if (report.playback.length) {
    const lastCheck=report.playback.at(-1);
    $('refined').hidden=false;
    label('before',gap(report.playback[0].maxError));
    label('after',gap(lastCheck.maxError));
    label('tested',lastCheck.samples);
  }
  function nearest(t) {
    let lo=0,hi=last;
    while (hi-lo>1) {
      const mid=(lo+hi)>>1;
      if (samples[mid].time<t) lo=mid; else hi=mid;
    }
    return t-samples[lo].time<samples[hi].time-t ? lo : hi;
  }
  const prompt=new Option('Jump to waypoint','');
  prompt.disabled=true;
  waypoints.add(prompt);
  const stops=report.targets.map(([t],i) => {
    const index=nearest(t);
    waypoints.add(new Option('Waypoint '+(i+1)+' · '+seconds(t),String(index)));
    return index;
  });
  const view=motionStage(project,$,geometry,tracks);
  const graph=errorGraph($('graph'),report,plan.duration,t => jump(nearest(t)));
  let track=tracks.solved,index=0,request=null;
  function seek(i) {
    index=i;
    time.value=i;
    const {target,time:t}=samples[i];
    const {actual,error}=track.samples[i];
    const pose=view(track,i);
    graph(track,i);
    const fail=error>tolerance;
    $('peak').classList.toggle('missed',track.samples[track.worst].error>tolerance);
    $('tracking').classList.toggle('missed',fail);
    label('status',fail ? 'Above limit' : 'Within limit');
    label('distance',gap(error));
    label('peak',gap(track.samples[track.worst].error));
    label('clock',seconds(t));
    time.setAttribute('aria-valuetext',seconds(t));
    label('count','Sample '+(i+1)+' / '+samples.length);
    waypoints.value=stops.includes(i) ? String(i) : '';
    $('prev').disabled=i===0;
    $('next').disabled=i===last;
    rows.forEach(([goal,at],j) => {
      goal.textContent=decimal(target[j]*1000);
      at.textContent=decimal(actual[j]*1000);
    });
    joints.forEach((node,j) => {
      const id=controls[j];
      node.textContent=value(id,pose.get(id).value);
    });
  }
  function playing(enabled) {
    if (request!==null) cancelAnimationFrame(request);
    request=null;
    play.title=enabled ? 'Pause' : 'Play';
    play.setAttribute('aria-label',play.title);
    play.querySelector('path').setAttribute('d',enabled ? 'M5 4h5v16H5zM14 4h5v16h-5z' : 'M6 3v18l15-9z');
  }
  function jump(i) { playing(false); seek(i); }
  $('prev').onclick=() => jump(stops.findLast(n => n<index) ?? 0);
  $('next').onclick=() => jump(stops.find(n => n>index) ?? last);
  $('worst').onclick=() => jump(track.worst);
  waypoints.onchange=() => jump(Number(waypoints.value));
  time.oninput=() => jump(time.valueAsNumber);
  for (const button of $('mode').children) button.onclick=() => {
    track=tracks[button.id];
    for (const b of $('mode').children) b.setAttribute('aria-pressed',button===b);
    seek(index);
  };
  play.onclick=() => {
    if (request!==null) return playing(false);
    playing(true);
    if (index===last) seek(0);
    const start=performance.now()-samples[index].time*1000;
    function step(now) {
      const t=(now-start)/1000;
      const i=nearest(t);
      if (i!==index) seek(i);
      if (t>=plan.duration) playing(false);
      else request=requestAnimationFrame(step);
    }
    request=requestAnimationFrame(step);
  };
  seek(0);
}

const $=id => document.getElementById(id);
try {
  reviewMotion(JSON.parse($('project').textContent),$);
} catch (error) {
  $('error').hidden=false;
  $('error').textContent=error.message;
}
