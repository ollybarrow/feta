const pad = n => String(n).padStart(2,'0');
let playing = 0, active = -1;
function pause() {
  cancelAnimationFrame(playing);
  playing = 0;
  $('playIcon').setAttribute('d','M6 3v18l15-9Z');
  $('play').setAttribute('aria-label','Play');
}
function togglePlay() {
  if (playing) return pause();
  const start = performance.now(), {frame,board,count} = edit.state;
  function tick(now) {
    const pos = (frame + Math.floor((now-start)*board.fps/1000)) % count;
    if (pos !== edit.state.frame) seek(pos,false);
    playing = requestAnimationFrame(tick);
  }
  $('playIcon').setAttribute('d','M5 4h4v16H5zM15 4h4v16h-4z');
  $('play').setAttribute('aria-label','Pause');
  playing = requestAnimationFrame(tick);
}
function seek(frame,stop=true) {
  if (stop) pause();
  edit.seek(frame);
  paint();
}
function timeline() {
  const {board,count,index,frame} = edit.state;
  const strip = $('shots');
  if (active !== index) {
    if (strip.children[active]) strip.children[active].setAttribute('aria-current','false');
    const cut = strip.children[index];
    cut.setAttribute('aria-current','true');
    const view = strip.getBoundingClientRect(), item = cut.getBoundingClientRect();
    if (item.left < view.left || item.right > view.right) strip.scrollLeft += item.left-view.left-10;
    active = index;
  }
  const seconds = Math.floor(frame/board.fps);
  $('shot').textContent = 'Shot '+pad(index+1);
  $('frame').textContent = 'F '+frame+' / '+(count-1);
  $('clock').textContent = [Math.floor(seconds/60),seconds%60,frame%board.fps].map(pad).join(':');
  $('scrub').value = frame;
  $('earlier').disabled = index === 0;
  $('later').disabled = index === board.shots.length-1;
  $('prev').disabled = frame === 0;
  $('next').disabled = frame === count-1;
}

// Create thumbnails only for visible cuts. Retain unchanged images across edits.
let thumbnails = new Map();
const visible = new IntersectionObserver(entries => {
  let redraw = false;
  for (const {target,isIntersecting} of entries) {
    if (!isIntersecting || !target.isConnected || target.dataset.ready) continue;
    const {board,cuts} = edit.state;
    const i = Number(target.dataset.index);
    const aspect = board.size[0]/board.size[1];
    target.width = Math.max(1,Math.round(192*Math.min(1,aspect)));
    target.height = Math.max(1,Math.round(192/Math.max(1,aspect)));
    backdrop(target,board.shots[i]);
    draw(sample(i,cuts[i]),target);
    target.dataset.ready = 'true';
    visible.unobserve(target);
    redraw = true;
  }
  if (redraw) draw(sample());
});
function rebuild() {
  const {board,cuts,count} = edit.state;
  $('spec').textContent = board.size.join(' × ')+'  ·  '+board.fps+' fps';
  $('viewport').style.setProperty('--aspect',board.size[0]/board.size[1]);
  $('total').textContent = board.shots.length+'  ·  '+(count/board.fps).toFixed(2)+' s';
  $('scrub').max = count-1;
  $('remove').disabled = board.shots.length === 1;
  $('copy').disabled = $('add').disabled = board.shots.length === 128;
  visible.disconnect();
  const next = new Map();
  const buttons = board.shots.map((shot,i) => {
    const button = document.createElement('button');
    button.className = 'cut';
    const key = JSON.stringify([shot,cuts[i],board.size]);
    const thumb = thumbnails.get(key) ?? document.createElement('canvas');
    thumb.dataset.index = i;
    next.set(key,thumb);
    const info = document.createElement('span'), seq = document.createElement('b');
    seq.textContent = pad(i+1);
    const duration = document.createElement('small');
    duration.textContent = 'F '+cuts[i]+' – '+(cuts[i]+shot.frames-1);
    info.append(seq,shot.focus ?? 'Whole model',duration);
    button.title = shot.focus ?? 'Whole model';
    button.append(thumb,info);
    button.onclick = () => seek(cuts[i]);
    if (!thumb.dataset.ready) visible.observe(thumb);
    return button;
  });
  thumbnails = next;
  active = -1;
  $('shots').replaceChildren(...buttons);
  $('undo').disabled = !edit.undo;
  $('redo').disabled = !edit.redo;
  resize();
  paint();
}
function bindTimeline() {
  $('play').onclick = togglePlay;
  $('scrub').oninput = () => seek($('scrub').valueAsNumber);
  $('prev').onclick = () => seek(edit.state.frame-1);
  $('next').onclick = () => seek(edit.state.frame+1);
  for (const id of ['add','copy','remove','earlier','later']) {
    $(id).onclick = () => update(() => edit.arrange(id));
  }
  $('undo').onclick = () => update(() => edit.restore(true));
  $('redo').onclick = () => update(() => edit.restore(false));
  document.addEventListener('keydown',event => {
    if (event.target.matches('input,select')) return;
    if ((event.metaKey || event.ctrlKey) && event.key.toLowerCase() === 'z') {
      event.preventDefault();
      update(() => edit.restore(!event.shiftKey));
    } else if (event.code === 'Space' && !event.target.matches('button')) {
      event.preventDefault();
      if (!event.repeat) togglePlay();
    } else if (event.key === 'ArrowLeft' || event.key === 'ArrowRight') {
      event.preventDefault();
      seek(edit.state.frame + (event.key === 'ArrowLeft' ? -1 : 1));
    }
  });
}
