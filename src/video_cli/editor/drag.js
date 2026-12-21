// Start only on an existing card or a timeline bar. A tap still selects it.
// Capture on the stable parent, since edits replace individual timeline rows.
function drag(element,down,cue,propose) {
  const pointer = down.pointerId;
  const i = plan.cues.indexOf(cue);
  if (i<0 || !valid.includes(cue)) return;
  pauseFilm();
  let moving = false, changed = false;
  function move(e) {
    if (e.pointerId!==pointer || !e.buttons) return;
    if (!moving && Math.hypot(down.clientX-e.clientX,down.clientY-e.clientY)<4) return;
    if (plan.cues[i] !== cue) { finish(e); return; }
    moving = true;
    element.setPointerCapture(pointer);
    clearHover();
    const edit = propose(e);
    const error = cueError({...cue,...edit},plan.cues.filter(c => c!==cue));
    if (error) { say(error); return; }
    if (Object.keys(edit).every(k => cue[k]===edit[k])) return;
    if (!changed) remember();
    changed = true;
    selected = i;
    Object.assign(cue,edit);
    say('Editing “'+cue.text+'” · Frames '+cue.start+'–'+(cue.end-1));
    refresh();
  }
  function finish(e) {
    if (e.pointerId!==pointer) return;
    window.removeEventListener('pointermove',move,true);
    window.removeEventListener('pointerup',finish,true);
    window.removeEventListener('pointercancel',finish,true);
    if (!moving) return;
    if (element.hasPointerCapture(pointer)) element.releasePointerCapture(pointer);
    // A click synthesized at the release point must not add a second label.
    function ignore(event) { event.stopImmediatePropagation(); }
    element.addEventListener('click',ignore,{capture:true,once:true});
    setTimeout(() => element.removeEventListener('click',ignore,true),0);
  }
  window.addEventListener('pointermove',move,true);
  window.addEventListener('pointerup',finish,true);
  window.addEventListener('pointercancel',finish,true);
}

canvas.onpointerdown = down => {
  if (!down.isPrimary || down.button!==0 || displayed!==index) return;
  const {card} = picked(down);
  if (!card) return;
  const rect = canvas.getBoundingClientRect();
  drag(canvas,down,card.cue,e => {
    const row = clamp(Math.floor(3*(e.clientY-rect.top)/rect.height),0,2);
    return {slot:slots[2*row+Number(e.clientX>rect.left+rect.width/2)]};
  });
};

tracks.onpointerdown = down => {
  if (!down.isPrimary || down.button!==0 || count===1) return;
  const bar = down.target.closest('.bar');
  if (!bar) return;
  const cue = plan.cues[Number(bar.dataset.id)], {start,end} = cue;
  const width = bar.parentElement.getBoundingClientRect().width;
  const side = down.target.dataset.side;
  const length = Math.max(1,2*(cue.fade || 0));
  drag(tracks,down,cue,e => {
    const delta = Math.round(count*(e.clientX-down.clientX)/width);
    if (side==='in') return {start:clamp(start+delta,0,end-length)};
    if (side==='out') return {end:clamp(end+delta,start+length,total)};
    const shift = clamp(delta,-start,total-end);
    return {start:start+shift,end:end+shift};
  });
};
