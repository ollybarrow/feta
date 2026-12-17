function show(i) {
  index = Math.max(0,Math.min(total-1,i));
  const layer = layers[index];
  slider.value = index+1;
  get('layerNo').textContent = layer ? number(index+1) : '—';
  get('height').textContent = layer ? 'Z '+number(layer.z,4)+' mm' : '';
  get('count').textContent = number(layer?.count ?? 0)+' moves';
  get('position').textContent = (layer ? index+1 : 0)+' / '+total;
  get('back').disabled = index===0;
  get('forward').disabled = index>=total-1;
  redraw();
}
function playing(on) {
  clearInterval(timer);
  timer = null;
  if(on && total>1) {
    if(index>=total-1) show(0);
    timer = setInterval(() => {
      show(index+1);
      if(index>=total-1) playing(false);
    },1000/Number(get('speed').value));
  }
  get('symbol').setAttribute('d',timer ? 'M6 4h4v16H6zM14 4h4v16h-4z' : 'M7 4v16l13-8z');
  const text = timer ? 'Pause layers' : 'Play layers';
  get('play').setAttribute('aria-label',text);
  get('play').title = text;
}
function step(i) { playing(false); show(i); }
get('play').onclick = () => playing(!timer);
get('back').onclick = () => step(index-1);
get('forward').onclick = () => step(index+1);
get('speed').onchange = () => { if(timer) playing(true); };
slider.oninput = () => step(Number(slider.value)-1);
for(const id of ['travel','colours','previous']) get(id).onchange = () => redraw();
get('reset').onclick = () => fit(false);
get('fit').onclick = () => fit(true);
get('plus').onclick = () => zoom(1.3);
get('minus').onclick = () => zoom(1/1.3);
canvas.onwheel = e => {
  e.preventDefault();
  zoom(Math.exp(Math.max(-1,Math.min(1,-e.deltaY/400))),e.offsetX,e.offsetY);
};
let drag = null;
canvas.onpointerdown = e => {
  canvas.setPointerCapture(e.pointerId);
  drag = [e.clientX-ox,e.clientY-oy];
};
canvas.onpointermove = e => {
  if(!drag) return;
  ox = e.clientX-drag[0]; oy = e.clientY-drag[1];
  redraw(true);
};
canvas.onlostpointercapture = () => { drag = null; };
canvas.ondblclick = () => fit(true);
document.addEventListener('keydown', e => {
  if(e.altKey || e.ctrlKey || e.metaKey || e.target.matches('select,input')) return;
  if(e.key===' ' && e.target.matches('button')) return;
  switch(e.key) {
    case 'ArrowLeft': case 'ArrowDown': step(index-1); break;
    case 'ArrowRight': case 'ArrowUp': step(index+1); break;
    case ' ': playing(!timer); break;
    case 'f': fit(true); break;
    case '0': fit(false); break;
    case '+': case '=': zoom(1.3); break;
    case '-': zoom(1/1.3); break;
    default: return;
  }
  e.preventDefault();
});
show(0);
