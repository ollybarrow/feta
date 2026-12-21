function motionEnvelope(project,$) {
  const {report,plan}=project;
  const {cell,cells,boxes,parts,volume,min,max}=report;
  const mm=n => Number((n*1000).toPrecision(6))+' mm';
  const count=(n,name,suffix='s') => n.toLocaleString('en-US')+' '+name+(n===1 ? '' : suffix);
  const [unit,factor]=volume>=1 ? ['m³',1] : volume>=.001 ? ['L',1000] : ['cm³',1e6];
  $('name').textContent=plan.name;
  $('name').title=plan.name;
  $('volume').textContent=Number((volume*factor).toPrecision(5))+' '+unit;
  $('counts').textContent=count(cells,'cell')+' · '+count(boxes,'box','es');
  $('cell').textContent=mm(cell);
  $('margin').textContent=mm(report.margin);
  $('selection').textContent=count(parts.length,'selected part');
  for (const name of parts) {
    const item=document.createElement('li');
    item.textContent=name;
    $('parts').append(item);
  }
  ['x','y','z'].forEach((id,i) => { $(id).textContent=mm(max[i]-min[i]); });
  const cut=$('cut'), time=$('time'), play=$('play');
  const layers=Math.round((max[1]-min[1])/cell);
  cut.max=layers;
  cut.value=layers;
  cut.disabled=layers<=1;
  const view=createStage(project,$);
  function level() {
    const full=cut.valueAsNumber===layers;
    $('full').disabled=full;
    $('height').textContent=full ? 'Full' : mm(min[1]+cell*cut.valueAsNumber);
    cut.setAttribute('aria-valuetext',$('height').textContent);
  }
  level();
  cut.oninput=() => { level(); view.render(); };
  $('full').onclick=() => { cut.value=layers; cut.oninput(); };

  const seconds=n => n.toFixed(3)+' s';
  const duration=plan.duration;
  time.max=duration;
  $('duration').textContent=seconds(duration);
  let request=null;
  function playing(enabled) {
    if (request!==null) cancelAnimationFrame(request);
    request=null;
    play.title=enabled ? 'Pause' : 'Play';
    play.setAttribute('aria-label',play.title);
    play.querySelector('path').setAttribute('d',enabled ? 'M5 4h5v16H5zM14 4h5v16h-5z' : 'M6 3v18l15-9z');
  }
  function seek(t) {
    time.value=t;
    $('clock').textContent=seconds(t);
    time.setAttribute('aria-valuetext',seconds(t));
    view.seek(t);
  }
  $('clock').textContent=seconds(0);
  time.oninput=() => { playing(false); seek(time.valueAsNumber); };
  play.onclick=() => {
    if (request!==null) return playing(false);
    playing(true);
    const offset=time.valueAsNumber===duration ? 0 : time.valueAsNumber;
    const start=performance.now();
    function step(now) {
      const t=Math.min(duration,offset+Math.max(0,now-start)/1000);
      seek(t);
      if (t>=duration) playing(false);
      else request=requestAnimationFrame(step);
    }
    request=requestAnimationFrame(step);
  };
  for (const button of $('layers').children) {
    button.onclick=() => {
      const isolate=button.id==='onlyEnvelope';
      const reframe=isolate!==$('model').hidden;
      if (isolate) playing(false);
      for (const b of $('layers').children) b.setAttribute('aria-pressed',b===button);
      $('model').hidden=play.disabled=time.disabled=isolate;
      $('envelope').hidden=$('slice').hidden=button.id==='onlyModel';
      if (reframe) view.fit(); else view.render();
    };
  }
}

const $=id => document.getElementById(id);
try {
  motionEnvelope(JSON.parse($('project').textContent),$);
} catch (error) {
  $('error').hidden=false;
  $('error').textContent=error.message;
}
