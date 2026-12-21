// Use the encoder's unscaled glyph metrics and single-precision advances.
// Browser font measurement can differ with hinting, DPI and ligatures.
const [W,H] = film.size, shortSide = Math.min(W,H), f32 = Math.fround;
const shots = [];
let total = 0;
for (const shot of film.storyboard.shots) {
  shots.push({start:total, end:total + shot.frames});
  total += shot.frames;
}
const names = new Map();
for (const p of film.frames[0].parts) names.set(p.name, !names.has(p.name) && !!p.name.trim());
const slots = ['topLeft','topRight','middleLeft','middleRight','bottomLeft','bottomRight'];
const onAt = (cue,n) => cue.start <= n && n < cue.end;
const intersects = (a,b) => a.start < b.end && a.end > b.start;
const unit = f32(shortSide / 720);

function lineWidth(text,height) {
  let pen = 0, last = '';
  const size = f32(height / metrics.height);
  for (const ch of text) {
    if (last) pen = f32(pen + f32((metrics.kern[last+ch] || 0) * size));
    pen = f32(pen + f32(metrics.widths[ch] * size));
    last = ch;
  }
  return Math.ceil(pen);
}

function card(cue) {
  const title = Math.max(17, Math.round(f32(36 * unit)));
  const detail = Math.max(13, Math.round(f32(26 * unit)));
  const pad = Math.max(8, Math.floor(title * 4 / 9));
  const margin = Math.max(10, Math.floor(shortSide / 21));
  const width = Math.max(lineWidth(cue.text,title),lineWidth(cue.detail || '',detail)) + 3*pad;
  const height = title + 2*pad + (cue.detail ? detail + Math.floor(pad/4) : 0);
  const x = cue.slot.endsWith('Left') ? margin : W - margin - width;
  const y = cue.slot.startsWith('top') ? margin :
    cue.slot.startsWith('middle') ? Math.floor((H-height)/2) : H-margin-height;
  return {box:[x,y,width,height], title, detail, pad, wide:width + margin * 2 > Math.floor(W/2)};
}

function lineError(text) {
  if (typeof text !== 'string' || !text.trim()) return 'Enter a label or remove the empty line.';
  if ([...text].length > 64) return 'Keep each line to 64 characters.';
  for (const ch of text) {
    if (!Object.hasOwn(metrics.widths,ch) || /\p{Cc}/u.test(ch)) return 'Unsupported character “'+ch+'”.';
  }
  return '';
}

function cueError(c,other) {
  if (!c || typeof c !== 'object' || Object.keys(c).some(k =>
    !['part','text','detail','slot','start','end','fade'].includes(k))) return 'Unknown label field.';
  if (!names.get(c.part)) return 'Choose a unique part from this film.';
  if (!slots.includes(c.slot)) return 'Choose one of the six positions.';
  if (![c.start,c.end].every(Number.isInteger) || c.start < 0 || c.start >= c.end || c.end > total)
    return 'Use start < end within frames 0–'+total+'.';
  if ('fade' in c && (!Number.isInteger(c.fade) || c.fade < 0 || c.fade*2 > c.end-c.start))
    return 'Fade must be 0 to '+Math.floor((c.end-c.start)/2)+' frames.';
  const message = lineError(c.text) || ('detail' in c && lineError(c.detail));
  if (message) return message;
  if (card(c).wide) return 'Shorten the text to fit this frame.';
  for (const b of other) {
    if (!intersects(c,b)) continue;
    if (c.part === b.part) return 'This part already has a label during that interval.';
    if (c.slot === b.slot) return 'Position taken by “'+b.text+'”. Pick another or adjust the timing.';
  }
  return '';
}

function validate(plan) {
  if (!plan || typeof plan !== 'object' || Object.keys(plan).some(k => !['accent','cues'].includes(k)) ||
      !Array.isArray(plan.cues) || !plan.cues.length || plan.cues.length > 128)
    return 'Use a Feta plan with 1–128 labels.';
  if ('accent' in plan && (typeof plan.accent !== 'string' || !/^#[0-9a-f]{6}$/i.test(plan.accent)))
    return 'Use a six-digit hex accent.';
  for (let i = 0; i < plan.cues.length; i++) {
    const msg = cueError(plan.cues[i], plan.cues.slice(0,i));
    if (msg) return 'Label '+(i+1)+' · '+msg;
  }
  if (new Blob([JSON.stringify(plan)]).size > 262144) return 'Reduce plan size to 256 KiB.';
  return '';
}
