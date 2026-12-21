const $ = id => document.getElementById(id);
const {scene,plan,review} = JSON.parse($('project').textContent);
let motion,viewport,analysisPanel;
function report(message) {
  $('error').textContent=message;
  $('error').hidden=!message;
}
function refresh() {
  $('model').textContent=motion.state.plan.name;
  $('spec').textContent=scene.parts.length+' parts';
  $('undo').disabled=!motion.undo;
  $('redo').disabled=!motion.redo;
  $('save').disabled=!motion.state.plan.joints.length;
  viewport.paint();
  inspect();
  lanes();
}
function update(fn) {
  pause();
  viewport.pick(false);
  try {
    fn();
    report('');
  } catch (error) {
    report(error.message);
  }
  refresh();
}
function bindProject() {
  $('open').onclick=() => { pause(); $('file').click(); };
  $('file').onchange=async () => {
    const file=$('file').files[0];
    if (!file) return;
    $('file').value='';
    if (file.size>16*1024*1024) return report('Choose motion JSON of at most 16 MiB.');
    try {
      const input=JSON.parse(await file.text());
      update(() => motion.load(input));
    } catch {
      report('Could not read this motion JSON.');
    }
  };
  $('save').onclick=() => {
    pause();
    const link=document.createElement('a');
    const file=new Blob([JSON.stringify(motion.state.plan)],{type:'application/json'});
    link.href=URL.createObjectURL(file);
    link.download='motion.json';
    link.click();
    setTimeout(() => URL.revokeObjectURL(link.href),30000);
  };
  $('undo').onclick=() => update(() => motion.restore(true));
  $('redo').onclick=() => update(() => motion.restore(false));
  document.addEventListener('keydown',e => {
    if (e.key==='Escape') viewport.pick(false);
    if (e.target.matches('input,select')) return;
    if ((e.metaKey || e.ctrlKey) && e.key.toLowerCase()==='z') {
      e.preventDefault();
      update(() => motion.restore(!e.shiftKey));
    } else if (e.code==='Space' && !e.target.matches('button')) {
      e.preventDefault();
      if (!e.repeat) togglePlay();
    } else if (e.key==='ArrowLeft' || e.key==='ArrowRight') {
      e.preventDefault();
      step(e.key==='ArrowLeft' ? -1 : 1);
    }
  });
}
try {
  motion=createMotion(scene,review?.schedule || review?.timing ? review.alternative.plan : plan);
  if (review) analysisPanel=createReview(plan,review);
  // Measure the stage with the correct inspector (new, slider or hinge) visible.
  bindInspector();
  inspect();
  viewport=makeViewport(scene,motion,analysisPanel);
  bindProject();
  bindTimeline();
  refresh();
  $('image').addEventListener('webglcontextlost',() => {
    pause();
    report('3D preview interrupted. Export your motion before reloading.');
  });
} catch (error) {
  report(error.message);
}
