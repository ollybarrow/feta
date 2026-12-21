const $ = id => document.getElementById(id);
const {storyboard,scene} = JSON.parse($('project').textContent);
const camera = createCamera(scene);
const subjects = new Map();
for (const part of scene.parts) subjects.set(part.name,subjects.has(part.name) ? null : part);
const fits = new WeakMap();
let edit, geometry, draw;
function sample(index = edit.state.index, frame = edit.state.frame) {
  const {board,cuts} = edit.state;
  const shot = board.shots[index];
  if (!fits.has(shot)) fits.set(shot,camera.fit(board,shot));
  const part = subjects.get(shot.focus);
  const center = part ? geometry.center(part,frame) : undefined;
  const view = camera.view(board,shot,frame-cuts[index],fits.get(shot),center);
  return {view,frame,aspect:board.size[0]/board.size[1]};
}
function backdrop(element,shot) {
  const studio = shot.background === 'studio';
  element.classList.toggle('studio',studio);
  element.style.backgroundColor = studio ? '' : shot.background;
}
function paint() {
  backdrop($('viewport'),edit.state.shot);
  draw(sample());
  timeline();
  inspect();
}
function resize() {
  const canvas = $('image');
  const scale = Math.min(window.devicePixelRatio,2,2048/Math.max(canvas.clientWidth,canvas.clientHeight,1));
  const w = Math.max(192,Math.round(canvas.clientWidth*scale));
  const h = Math.max(192,Math.round(canvas.clientHeight*scale));
  if (canvas.width !== w) canvas.width = w;
  if (canvas.height !== h) canvas.height = h;
}
function report(message) {
  $('error').textContent = message;
  $('error').hidden = !message;
}
let refresh;
function update(operation,gesture=false) {
  pause();
  try {
    operation();
    report('');
  } catch (error) {
    report(error.message);
  }
  clearTimeout(refresh);
  if (gesture) {
    // Refresh the thumbnail after the gesture settles, avoiding GPU readback
    // on each pointer event. Only the key or anchor can change during a drag.
    paint();
    $('undo').disabled = !edit.undo;
    $('redo').disabled = !edit.redo;
    refresh = setTimeout(rebuild,200);
  } else rebuild();
}
function bindFiles() {
  $('save').onclick = () => {
    pause();
    const link = document.createElement('a');
    link.href = URL.createObjectURL(new Blob([JSON.stringify(edit.state.board)],{type:'application/json'}));
    link.download = 'storyboard.json';
    link.click();
    setTimeout(() => URL.revokeObjectURL(link.href),30000);
  };
  $('open').onclick = () => { pause(); $('file').click(); };
  $('file').onchange = async () => {
    const file = $('file').files[0];
    if (!file) return;
    $('file').value = '';
    if (file.size > 262144) return report('Choose a storyboard of at most 256 KiB.');
    try {
      const data = JSON.parse(await file.text());
      update(() => edit.replace(data));
    } catch {
      report('Could not read the storyboard. Choose a valid JSON file.');
    }
  };
}
try {
  edit = createEdit(camera,storyboard);
  geometry = createGeometry(scene);
  draw = createRenderer($('image'),scene,geometry);
  bindInspector();
  bindTimeline();
  bindViewport($('image'));
  bindFiles();
  rebuild();
  new ResizeObserver(() => { resize(); draw(sample()); }).observe($('viewport'));
  $('image').addEventListener('webglcontextlost',() => {
    pause();
    report('3D preview interrupted. Export your JSON before reloading.');
  });
} catch (error) {
  report(error.message);
}
