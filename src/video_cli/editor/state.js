const frames = film.frames, count = frames.length, first = frames[0].frame;
const last = frames[count-1].frame, current = () => frames[index];
const accent = '#ff5829';
let plan = film.callouts || {cues:[]};
let index = 0, selected = plan.cues.findIndex(c => onAt(c,first));
let valid = [], playing = false, showLabels = true;
const before = [], after = [];
const selectedCue = () => plan.cues[selected];
const say = text => { $('message').textContent = text; };
const clamp = (x,min,max) => Math.min(max,Math.max(min,x));

function snapshot() {
  return {plan:structuredClone(plan),selected,index};
}

let group;
function remember(field) {
  if (!field || field !== group) {
    before.push(snapshot());
    if (before.length > 50) before.shift();
  }
  group = field;
  after.length = 0;
}

function revert(source,dest) {
  if (!source.length) return;
  group = null;
  dest.push(snapshot());
  ({plan,selected,index} = source.pop());
  pauseFilm();
  refresh();
  seek(index);
}

function choose(i,jump) {
  pauseFilm();
  group = null;
  selected = i;
  const c = selectedCue();
  if (jump && c && Number.isInteger(c.start) && Number.isInteger(c.end) && c.start<c.end && intersects(c,{start:first,end:last+1}) && !onAt(c,current().frame))
    seek(Math.max(first,c.start)-first);
  refresh();
}

// Claim the current shot where possible. Never overwrite a label in an
// unexported portion of the film, even for a one-frame review.
function newCue(part) {
  pauseFilm();
  const {frame,shot} = current();
  const existing = plan.cues.findIndex(c => c.part===part && onAt(c,frame));
  if (existing >= 0) { choose(existing); return; }
  if (!names.get(part)) return say('Choose a part with a unique name.');
  if (plan.cues.length >= 128) return say('This plan has reached 128 labels.');
  const options = slots.map(slot => {
    let {start,end} = shots[shot];
    for (const other of valid) {
      if (other.part !== part && other.slot !== slot) continue;
      if (onAt(other,frame)) return null;
      if (other.end <= frame) start = Math.max(start,other.end);
      if (other.start > frame) end = Math.min(end,other.start);
    }
    let text = part.trim();
    const cue = {part,slot,start,end,text};
    if (lineError(text) || card(cue).wide) cue.text = 'Label';
    return cue;
  }).filter(Boolean);
  if (!options.length) return say('All positions are occupied here. Move a label or choose another frame.');
  // Try the longest span first, preferring a position whose pin is visible.
  const ready = tracker && displayed === index;
  const others = activeCards(ready);
  let best = null, rank = -1;
  for (const c of options) {
    let score = c.end - c.start;
    if (ready && others.length < 6) {
      const hits = tracker.locate([...others,{part, ...card(c)}]);
      if (hits.at(-1).target) score += (1 + hits.filter(p => p.target).length) * (total+1);
    }
    if (score > rank) { rank = score; best = c; }
  }
  remember();
  plan.cues.push(best);
  labels(true);
  choose(plan.cues.length-1);
  say('Label added for frames '+best.start+'–'+(best.end-1)+'. Edit the title and timing.');
}

function refresh(keepFields = false) {
  const cues = plan.cues, c = selectedCue();
  const error = cues.length ? validate(plan) : '';
  $('error').textContent = error;
  $('error').hidden = !error;
  $('save').disabled = !!error || !cues.length;
  $('undo').disabled = !before.length;
  $('redo').disabled = !after.length;
  $('properties').hidden = !c;
  $('remove').hidden = !c;
  $('intro').hidden = !!c;
  if (!keepFields) {
    $('part').value = c?.part || '';
    $('accent').value = plan.accent || accent;
    if (c) {
      $('title').value = c.text;
      $('detail').value = c.detail || '';
      $('start').value = c.start;
      $('end').value = c.end;
      $('fade').value = c.fade ?? 0;
    }
  }
  for (const btn of $('positions').children) btn.setAttribute('aria-pressed',btn.value===c?.slot);
  valid = [];
  for (const cue of cues) if (!cueError(cue,valid)) valid.push(cue);
  timeline();
  paint();
}

function activeCards(ready = true) {
  if (!ready) return [];
  const n = current().frame;
  return valid.filter(c => onAt(c,n)).map(c => {
    const opacity = Math.min(1, Math.min(n-c.start+1,c.end-n)/((c.fade || 0)+1));
    return {cue:c, part:c.part, opacity, ...card(c)};
  });
}
