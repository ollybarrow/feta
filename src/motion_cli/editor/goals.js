// Targets constrain only the timed stops. Between them, the tool is free
// to follow its detour, so there is no interpolated goal or tracking error.
function goalPanel({part,samples},data) {
  const menu=$('goal'), marker=$('goalMarker'), error=$('goalError');
  const visible=() => data() ? samples : [];
  const current=() => visible().find(s => s.time===motion.state.time);
  const precision=n => +n.toPrecision(4);
  $('goalPart').textContent=part;
  $('goalPart').title=part;
  for (const [i,s] of samples.entries()) {
    const entry=new Option('Goal '+(i+1)+' · '+(+s.time.toFixed(5))+' s',i);
    entry.title='XYZ  '+s.target.map(x => precision(1000*x)).join(', ')+' mm';
    menu.add(entry);
  }
  function jump(s) {
    if (!s) return;
    seek(s.time);
    // A previous zoom to a clearance pair can leave the goal off screen.
    const a=$('goalTarget').getBoundingClientRect(), b=marker.getBoundingClientRect();
    if (a.left<b.left || a.top<b.top || a.right>b.right || a.bottom>b.bottom) viewport.fit();
  }
  menu.onchange=() => jump(samples[menu.selectedIndex-1]);
  $('previousGoal').onclick=() => jump(samples.findLast(s => s.time<motion.state.time));
  $('nextGoal').onclick=() => jump(samples.find(s => s.time>motion.state.time));
  function render() {
    $('goalBar').hidden=!data();
    const s=current();
    menu.selectedIndex=s ? samples.indexOf(s)+1 : 0;
    menu.title=s ? menu.selectedOptions[0].title : 'Choose a goal to see its error';
    $('previousGoal').disabled=motion.state.time<=samples[0].time;
    $('nextGoal').disabled=motion.state.time>=samples.at(-1).time;
    error.hidden=!s;
    if (!s) return;
    const format=(n,unit) => (n>0 && n<.001 ? '<0.001' : precision(n))+unit;
    const angle=s.angleError===undefined ? '' : ' · '+format(s.angleError,'°');
    error.textContent='Error '+format(s.error*1000,' mm')+angle;
    error.title='Diamond marks the target. Dot marks the solved point.';
  }
  function mark(project) {
    const s=current();
    marker.style.display=s ? '' : 'none';
    if (!s) return;
    const a=project(s.target), b=project(s.actual);
    $('goalTarget').setAttribute('transform','translate('+a+')');
    $('goalActual').setAttribute('transform','translate('+b+')');
    $('goalOffset').setAttribute('d','M'+a+'L'+b);
  }
  return {visible,render,mark};
}
