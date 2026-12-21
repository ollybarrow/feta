const canvas = $('image'), ctx = canvas.getContext('2d');
const hitMap = document.createElement('canvas'), idCtx = hitMap.getContext('2d',{willReadFrequently:true});
canvas.width = hitMap.width = W;
canvas.height = hitMap.height = H;
canvas.style.width = 'min(100%,'+(62*W/H)+'vh)';
let displayed = -1, plate, tracker, busy = false, hover = null, cards = [];

async function decode(bytes) {
  const img = new Image();
  img.src = 'data:image/png;base64,'+bytes;
  await img.decode();
  return img;
}

// Only one decode at a time. During a long seek, discard stale results
// before drawing or picking the next frame. Never rescale the ID image.
async function display() {
  if (busy) return;
  busy = true;
  try {
    while (displayed !== index) {
      const n = index, frame = current();
      const [rgb,ids] = await Promise.all([decode(frame.plate),decode(frame.ids)]);
      if (n !== index) continue;
      idCtx.drawImage(ids,0,0);
      tracker = makeTracker(idCtx.getImageData(0,0,W,H),frame.parts);
      plate = rgb;
      displayed = n;
    }
    paint();
  } catch {
    pauseFilm();
    say('Unable to decode this frame. Try a smaller export.');
  } finally {
    busy = false;
  }
}

const paper = '#fbfbf9';
function pin({box,target,opacity}) {
  const [x,y,w,h] = box, [px,py] = target;
  const scale = Math.max(.54,unit), inset = Math.ceil(scale*11);
  ctx.save();
  ctx.globalAlpha = opacity;
  ctx.strokeStyle = paper;
  ctx.lineWidth = scale*3.3;
  ctx.shadowColor = '#000b';
  ctx.shadowBlur = 2*scale;
  ctx.beginPath();
  ctx.moveTo(px+.5,py+.5);
  ctx.lineTo(clamp(px,x+inset,x+w-inset),clamp(py,y+inset,y+h-inset));
  ctx.stroke();
  ctx.beginPath();
  ctx.arc(px+.5,py+.5,scale*6.8,0,Math.PI*2);
  ctx.fillStyle = plan.accent || accent;
  ctx.fill();
  ctx.stroke();
  ctx.restore();
}

function label({box,opacity,title,detail,pad,cue}) {
  const [x,y,w,h] = box, scale = Math.max(.5,unit);
  ctx.save();
  ctx.globalAlpha = opacity;
  ctx.beginPath();
  ctx.roundRect(x,y,w,h,Math.round(scale*11));
  ctx.fillStyle = paper;
  ctx.shadowColor = '#0004';
  ctx.shadowBlur = 8*scale;
  ctx.fill();
  ctx.shadowBlur = 0;
  ctx.shadowColor = 'transparent';
  ctx.fillStyle = plan.accent || accent;
  const stripe = Math.round(16*scale);
  ctx.fillRect(x+stripe,y+stripe,Math.round(4*scale),h-2*stripe);
  function line(text,size,top,color) {
    const ratio = size / metrics.height;
    ctx.fillStyle = color;
    ctx.font = (metrics.em*ratio)+'px Ubuntu, sans-serif';
    ctx.fontKerning = 'none';
    ctx.fillText(text,x+pad*2,top + ratio*metrics.ascent,w-3*pad+1);
  }
  line(cue.text,title,y+pad,'#101820');
  if (cue.detail) line(cue.detail,detail,y+pad+title+Math.floor(pad/4),'#404c59');
  ctx.restore();
}

function draw() {
  ctx.drawImage(plate,0,0);
  if (hover) tracker.highlight(ctx,hover);
  if (!showLabels) return;
  for (const c of cards) if (c.target) pin(c);
  for (const c of cards) if (c.target) label(c);
}

function paint() {
  if (displayed !== index) return;
  const active = activeCards(), pins = tracker.locate(active);
  cards = active.map((a,i) => ({...a,...pins[i]}));
  const c = selectedCue(), found = cards.find(a => a.cue === c);
  const state = !c ? '' : found?.status || (valid.includes(c) ? 'inactive' : 'invalid');
  $('status').dataset.state = state;
  $('status').textContent = {inactive:'Outside interval',visible:'Visible',covered:'Pin covered',
    hidden:'Out of view',invalid:'Check label'}[state] || '';
  draw();
}

function picked(e) {
  const rect = canvas.getBoundingClientRect();
  const x = W*(e.clientX-rect.left)/rect.width, y = H*(e.clientY-rect.top)/rect.height;
  const c = showLabels && cards.find(({target,box:[a,b,w,h]}) => target && x>=a && x<a+w && y>=b && y<b+h);
  return c ? {card:c} : {part:tracker.pick(x,y)};
}

function clearHover() {
  hover = null;
  $('hover').hidden = true;
}

canvas.onpointermove = e => {
  if (canvas.hasPointerCapture(e.pointerId) || displayed !== index || playing || e.pointerType==='touch') return;
  const {card,part} = picked(e);
  canvas.style.cursor = card ? 'grab' : 'crosshair';
  const tip = $('hover'), bounds = $('stage').getBoundingClientRect();
  if (hover !== part) { hover = part; draw(); }
  tip.hidden = !(part || card);
  tip.textContent = card ? 'Drag to move · '+card.cue.text : part?.name || '';
  tip.style.left = clamp(e.clientX-bounds.left+12,4,bounds.width-tip.offsetWidth-5)+'px';
  tip.style.top = clamp(e.clientY-bounds.top-tip.offsetHeight-10,4,bounds.height-tip.offsetHeight-5)+'px';
};
canvas.onpointerleave = () => {
  clearHover();
  if (displayed === index) draw();
};
canvas.onclick = e => {
  pauseFilm();
  if (displayed !== index) return;
  const {part,card} = picked(e);
  clearHover();
  if (card) choose(plan.cues.indexOf(card.cue));
  else if (part) newCue(part.name);
  else choose(-1);
};
