const scrub = $('scrub'), tracks = $('tracks'), surface = $('timeline');
const percent = n => (n*100/count)+'%';
const two = n => String(n).padStart(2,'0');
const position = n => percent(n-first+.5);
scrub.min = first;
scrub.max = last;
scrub.style.left = count===1 ? 'calc(50% - 7px)' : 'calc('+percent(.5)+' - 7px)';
scrub.style.width = count===1 ? '14px' : 'calc('+percent(count-1)+' + 14px)';
for (const key of ['play','prev','next','scrub']) $(key).disabled = count===1;
$('spec').textContent = W+' × '+H+' · '+film.fps+' fps';

function marker(n,text,cls) {
  const el = document.createElement('span');
  el.className = cls;
  el.style.left = position(n);
  el.textContent = text;
  $('scale').append(el);
}
const step = Math.max(1,Math.ceil((count-1)/8));
for (let n=first;n<=last;n+=step) {
  if (n!==last && last-n<step) break;
  marker(n,n,'tick');
}
if ((last-first)%step) marker(last,last,'tick');
for (const {start} of shots) {
  if (start>first && start<=last) marker(start,'','cut');
}

function timeline() {
  const n = plan.cues.length;
  $('count').textContent = n+' label'+(n===1?'':'s')+' · Frames '+first+'–'+last+' of '+total;
  const rows = plan.cues.map((c,i) => {
    const row = document.createElement('button');
    row.className = 'track cue';
    row.setAttribute('aria-pressed',i===selected);
    row.onclick = () => choose(i,true);
    const name = document.createElement('span'), lane = document.createElement('span');
    name.textContent = c.text || 'Untitled';
    lane.className = 'lane';
    const ok = valid.includes(c);
    const times = ok ? c.start+'–'+(c.end-1) : 'Invalid';
    row.title = c.part+' · '+times;
    const bar = document.createElement('span');
    if (ok && c.end>first && c.start<=last) {
      const left = Math.max(c.start,first), right = Math.min(c.end,last+1);
      bar.style.left = percent(left-first);
      bar.style.width = percent(right-left);
      bar.className = 'bar';
      bar.textContent = times;
      bar.dataset.id = i;
      if (count > 1) {
        for (const side of ['in','out']) {
          if ((side==='in' && left!==c.start) || (side==='out' && right!==c.end)) continue;
          const grip = document.createElement('span');
          grip.dataset.side = side;
          grip.title = side==='in' ? 'Drag to trim start' : 'Drag to trim end';
          bar.append(grip);
        }
      }
    } else {
      bar.textContent = ok ? times+' · Outside preview' : 'Check label';
      bar.className = 'away';
    }
    lane.append(bar);
    row.append(name,lane);
    return row;
  });
  tracks.replaceChildren(...rows);
  if (!n) tracks.textContent = 'Click a part in the frame to create your first label.';
}

function seek(i) {
  if (!Number.isInteger(i)) return;
  index = (i+count)%count;
  const {frame,shot} = current();
  $('shot').textContent = 'Shot '+two(shot+1)+' / '+two(shots.length);
  const s = frame / film.fps;
  $('clock').textContent = two(Math.floor(s/60))+':'+two(Math.floor(s%60))+'.'+String(Math.floor(frame%film.fps*1000/film.fps)).padStart(3,'0');
  $('frame').textContent = 'Frame '+frame;
  scrub.value = frame;
  scrub.setAttribute('aria-valuetext','Frame '+frame);
  surface.style.setProperty('--cursor',position(frame));
  clearHover();
  display();
}

let timer;
function pauseFilm() {
  playing = false;
  clearInterval(timer);
  $('play').setAttribute('aria-label','Play');
  $('playIcon').setAttribute('d','M6 3l15 9-15 9Z');
}
function toggle() {
  if (playing || count===1) return pauseFilm();
  playing = true;
  clearHover();
  $('play').setAttribute('aria-label','Pause');
  $('playIcon').setAttribute('d','M5 4h5v16H5zm9 0h5v16h-5Z');
  timer = setInterval(() => { if (!busy) seek(index+1); },1000/film.fps);
}
scrub.oninput = () => { pauseFilm(); seek(+scrub.value-first); };
$('prev').onclick = () => { pauseFilm(); seek(index-1); };
$('next').onclick = () => { pauseFilm(); seek(index+1); };
$('play').onclick = toggle;
document.addEventListener('visibilitychange',() => { if (document.hidden) pauseFilm(); });
document.addEventListener('keydown',e => {
  if (/INPUT|SELECT|TEXTAREA/.test(e.target.tagName) || e.altKey) return;
  if (e.ctrlKey || e.metaKey) {
    if (e.key.toLowerCase()==='z') { e.preventDefault(); $(e.shiftKey?'redo':'undo').click(); }
    return;
  }
  if (e.key===' ' && e.target.tagName!=='BUTTON') { e.preventDefault(); toggle(); }
  if (e.key==='ArrowLeft') $('prev').click();
  if (e.key==='ArrowRight') $('next').click();
});
