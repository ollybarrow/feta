const display = x => Math.round(x*1e6)/1e6;
const units = j => j.kind === 'slider' ? 1000 : 1;
const keyIndex = () => motion.joint.keys.findIndex(([t]) => Math.fround(t)===Math.fround(motion.state.time));
function showKey() {
  const j = motion.joint;
  if (!j) return;
  const {time,rig} = motion.state;
  const scale=units(j), unit = scale === 1 ? '°' : ' mm';
  const value = rig.pose(time).get(j.id).value;
  if (j.drive) {
    $('drive').textContent='Driven by '+j.drive.joint+' × '+j.drive.ratio+' · '+display(value*scale)+unit;
    return;
  }
  const index = keyIndex();
  const range = j.keys.map(k => Math.abs(k[1]));
  const extent = Math.max(...range,scale === 1 ? 180 : Math.max(...scene.half)*.6);
  const [min,max] = j.limits ?? [-extent,extent];
  $('value').value=display(scale*(j.keys[index]?.[1] ?? value));
  $('time').value=j.keys[index]?.[0] ?? display(time);
  $('timing').textContent=index<0 ? 'Seek · s' : 'Key time · s';
  $('time').title=index<0 ? 'Seek to a time' : 'Move this key to a new time';
  $('unit').textContent=scale===1 ? 'Angle · °' : 'Travel · mm';
  const slider=$('travel');
  slider.min=min*scale;
  slider.max=max*scale;
  slider.step='any';
  slider.value=value*scale;
  slider.disabled=min===max;
  $('insert').disabled=index>=0;
  $('delete').disabled=index<0 || j.keys.length===1;
}
function inspect() {
  const {plan,part,active} = motion.state;
  const j=motion.joint;
  $('part').value=part ?? '';
  $('detach').disabled=!part || !j || (j.parts.length===1 && !plan.joints.some(c => c.parent===active));
  $('detach').hidden=!j;
  $('create').hidden=!!j;
  $('settings').hidden=!j;
  $('remove').hidden=!j;
  const count = j?.parts.length;
  const label = count ? count+(count===1 ? ' part' : ' parts') : 'Parent axis';
  $('kind').textContent=j ? j.kind+' · '+label : 'Unassigned';
  const checks = plan.checks?.length;
  $('checks').textContent=checks ? checks+(checks===1 ? ' check runs' : ' checks run')+' on native export. ' : '';
  const options = plan.joints.filter(other => other!==j).map(other => new Option(other.id,other.id));
  if (!j) {
    const previous=$('target').value;
    $('assignment').hidden=!options.length;
    $('target').replaceChildren(...options);
    if (plan.joints.some(item => item.id===previous)) $('target').value=previous;
    return;
  }
  $('joint').value=j.id;
  $('parent').replaceChildren(new Option('World',''),...options);
  $('parent').value=j.parent ?? '';
  $('axis').selectedIndex=0;
  for (let i=0; i<3; i++) {
    $('axis'+i).value=j.axis[i];
    if (j.axis[i]===1 && Math.hypot(...j.axis)===1) $('axis').selectedIndex=i+1;
    if (j.pivot) $('pivot'+i).value=display(j.pivot[i]*1000);
  }
  $('origin').hidden=j.kind!=='hinge';
  $('centre').disabled=!part;
  $('keyFields').hidden=!!j.drive;
  $('drive').hidden=!j.drive;
  $('ease').value=j.ease ?? 'linear';
  showKey();
}
function bindInspector() {
  const edit=fn => update(() => motion.edit(fn));
  for (const part of scene.parts) $('part').add(new Option(part.name,part.name));
  $('part').onchange=() => update(() => motion.select($('part').value));
  for (const kind of ['hinge','slider']) $(kind).onclick=() => update(() => motion.add(kind));
  $('attach').onclick=() => edit((_,s,plan) => {
    s.active=$('target').value;
    plan.joints.find(j => j.id===s.active).parts.push('part:'+s.part);
  });
  $('detach').onclick=() => edit((j,s) => {
    j.parts=j.parts.filter(name => name!=='part:'+s.part);
    s.active=undefined;
  });
  $('remove').onclick=() => update(() => motion.remove());
  $('joint').onchange=() => update(() => motion.rename($('joint').value));
  $('parent').onchange=() => edit(j => {
    if ($('parent').value) j.parent=$('parent').value;
    else delete j.parent;
  });
  $('axis').onchange=() => {
    const i=$('axis').selectedIndex-1;
    if (i>=0) edit(j => { j.axis=[0,1,2].map(k => Number(k===i)); });
  };
  for (let i=0;i<3;i++) {
    $('axis'+i).onchange=() => edit(j => { j.axis[i]=$('axis'+i).valueAsNumber; });
    $('pivot'+i).onchange=() => edit(j => { j.pivot[i]=$('pivot'+i).valueAsNumber/1000; });
  }
  $('centre').onclick=() => edit((j,s) => { j.pivot=[...motion.parts.get(s.part).center]; });
  $('ease').onchange=() => edit(j => { j.ease=$('ease').value; });
  $('time').onchange=() => update(() => {
    const i=keyIndex(), t=$('time').valueAsNumber;
    if (i<0) motion.seek(t);
    else motion.move(i,t);
  });
  $('value').onchange=() => update(() => motion.key($('value').valueAsNumber/units(motion.joint)));
  $('insert').onclick=() => update(() => {
    const {time,rig,active}=motion.state;
    motion.key(rig.pose(time).get(active).value);
  });
  $('delete').onclick=() => edit(j => { j.keys.splice(keyIndex(),1); });
  let gesture;
  $('travel').onpointerdown=() => { gesture={}; };
  $('travel').oninput=() => update(() => motion.key($('travel').valueAsNumber/units(motion.joint),gesture));
  $('travel').onchange=() => { gesture=null; };
  document.querySelectorAll('input,select').forEach(el => {
    el.addEventListener('focus',pause);
    el.onkeydown=e => { if (e.key==='Enter') el.blur(); };
  });
}
