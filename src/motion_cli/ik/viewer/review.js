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
  const seedSamples=samples.map(({time,target,targetOrientation}) => {
    const m=seedRig.pose(time).get(owners.get(part)).matrix;
    const actual=[0,1,2].map(i => m[i]*point[0]+m[i+3]*point[1]+m[i+6]*point[2]+m[i+9]);
    const sample={actual,error:Math.hypot(...actual.map((x,i) => x-target[i]))};
    if (targetOrientation) Object.assign(sample,seedOrientation(m,targetOrientation));
    return sample;
  });
  const tracks={seed:{rig:seedRig,samples:seedSamples},solved:{rig:compileRig(plan),samples}};
  const label=(id,text) => { $(id).textContent=text; };
  const seconds=t => t.toFixed(3)+' s';
  const mm=x => Number((x*1000).toPrecision(5))+' mm';
  const gap=x => x>0 && x<1e-6 && tolerance>=1e-6 ? '<0.001 mm' : mm(x);
  const degrees=x => x>0 && x<.001 && report.angleTolerance>=.001 ?
    '<0.001°' : Number(x.toPrecision(5))+'°';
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
  if (report.orientations) {
    $('angular').hidden=$('axes').hidden=false;
    $('angular').parentElement.classList.add('oriented');
    label('angleTolerance',degrees(report.angleTolerance));
    label('quantity','Position error');
    label('toolLegend','Tool');
    label('scope','Dashed axes show the target. Solid axes show the tool. Errors are sampled.');
  }
  label('duration',seconds(plan.duration));
  if (report.playback.length) {
    const lastCheck=report.playback.at(-1);
    $('refined').hidden=false;
    label('before',gap(report.playback[0].maxError));
    label('after',gap(lastCheck.maxError));
    label('tested',lastCheck.samples);
    if (report.orientations) {
      const list=$('tested').parentElement;
      for (const [name,row] of [['Initial angle',report.playback[0]],['Refined angle',lastCheck]]) {
        element(list,'dt',name);
        element(list,'dd',degrees(row.maxAngleError));
      }
    }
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
  let track=tracks.solved,index=0,request=null;
  function metric(panel,field,limit,format) {
    const peakIndices=new Map();
    for (const {samples:points} of Object.values(tracks)) {
      const peak=points.reduce((j,s,i) => s[field]>points[j][field] ? i : j,0);
      peakIndices.set(points,peak);
    }
    const canvas=panel.querySelector('canvas');
    const graph=errorGraph(canvas,samples,plan.duration,t => jump(nearest(t)),limit,field);
    const peak=panel.querySelector('button span');
    const readout=panel.querySelector('strong');
    const status=panel.querySelector('.row span');
    panel.querySelector('button').onclick=() => jump(peakIndices.get(track.samples));
    return i => {
      const points=track.samples;
      const value=points[i][field], maximum=points[peakIndices.get(points)][field];
      graph(points,i,maximum);
      peak.classList.toggle('missed',maximum>limit);
      panel.classList.toggle('missed',value>limit);
      status.textContent=value>limit ? 'Above limit' : 'Within limit';
      readout.textContent=format(value);
      peak.textContent=format(maximum);
    };
  }
  const position=metric($('tracking'),'error',tolerance,gap);
  const angle=report.orientations && metric($('angular'),'angleError',report.angleTolerance,degrees);
  function seek(i) {
    index=i;
    time.value=i;
    const {target,time:t}=samples[i];
    const {actual}=track.samples[i];
    const pose=view(track,i);
    position(i);
    if (angle) angle(i);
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
