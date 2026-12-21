const get = id => document.getElementById(id);
const {fps,size:[w,h],frames,layers:available} = JSON.parse(get('pass-data').textContent);
const layers = [['beauty','Beauty','Final colour'],['depth','Depth','16-bit grayscale'],['normal','Normals','Camera space'],['parts','Part IDs','Visible surfaces'],['mask','Mask','Selection']];
if (available.overlay) {
  layers.splice(1,0,['clean','Clean','Without labels'],['overlay','Overlay','Callouts with alpha']);
  get('choices').classList.add('extended');
}
const slider = get('slider'), play = get('play'), count = frames.length;
const number = n => String(n).padStart(2,'0');
let index = 0, active = 0, timer = 0;
get('hero').style.setProperty('--ratio',w/h);
get('spec').textContent = w+' × '+h+'  ·  '+fps+' fps  ·  '+count+(count===1?' frame':' frames');
slider.max = count-1;
for (const el of document.querySelectorAll('nav button,input')) el.disabled = count===1;
const buttons = layers.map(([key,label,caption],i) => {
  const button = document.createElement('button'), img = new Image(), text = document.createElement('span');
  img.alt = '';
  if (key==='overlay') img.className = 'alpha';
  text.textContent = label;
  text.appendChild(document.createElement('small')).textContent = caption;
  button.append(img,text);
  button.onclick = () => { active=i; show(index); };
  get('choices').append(button);
  return button;
});
function legend(parts) {
  const rows = parts.filter(p=>p.pixels>0).sort((a,b)=>b.pixels-a.pixels).map(p=>{
    const li = document.createElement('li'), chip = document.createElement('i');
    if (/^#[0-9a-f]{6}$/i.test(p.color)) chip.style.backgroundColor = p.color;
    li.append(chip);
    li.appendChild(document.createElement('bdi')).textContent = p.name || 'Part '+p.id;
    li.appendChild(document.createElement('code')).textContent = p.color;
    return li;
  });
  get('parts').replaceChildren(...rows);
  get('count').textContent = 'Visible parts ('+rows.length+')';
}
function tracking(cues) {
  const list = get('tracking');
  list.hidden = false;
  list.replaceChildren();
  if (!cues.length) list.textContent = 'No active callouts';
  for (const cue of cues) {
    const row = document.createElement('li');
    row.appendChild(document.createElement('bdi')).textContent = cue.part;
    row.appendChild(document.createElement('small')).textContent = cue.status;
    list.append(row);
  }
}
function show(n) {
  index = (n+count)%count;
  const {dir,frame,parts} = frames[index], [key,label] = layers[active];
  if (!/^[0-9]+$/.test(dir)) throw Error('Invalid frame directory');
  buttons.forEach((button,i)=>{
    button.firstChild.src = dir+'/'+layers[i][0]+'.png';
    button.setAttribute('aria-pressed',i===active);
  });
  get('hero').classList.toggle('alpha',key==='overlay');
  if (available.overlay) tracking(frames[index].callouts || []);
  get('hero').src = get('save').href = dir+'/'+key+'.png';
  get('save').download = key+'-'+dir+'.png';
  get('layer').textContent = label;
  const sec = frame/fps;
  get('time').textContent = number(Math.floor(sec/60))+':'+(sec%60).toFixed(3).padStart(6,'0');
  get('frame').textContent = 'Frame '+frame;
  slider.value = index;
  slider.setAttribute('aria-valuetext','Frame '+frame);
  get('legend').hidden = key!=='parts';
  if (key==='parts') legend(parts);
}
function running(on) {
  clearInterval(timer);
  timer = on ? setInterval(()=>show(index+1),1000/fps) : 0;
  play.setAttribute('aria-label',on?'Pause':'Play');
  get('icon').setAttribute('d',on?'M6 4h4v16H6zm8 0h4v16h-4Z':'M6 3l15 9-15 9Z');
}
play.onclick = () => running(!timer);
slider.oninput = () => { running(false); show(+slider.value); };
get('prev').onclick = () => { running(false); show(index-1); };
get('next').onclick = () => { running(false); show(index+1); };
get('choices').onkeydown = e => {
  const delta = {ArrowUp:-1,ArrowDown:1,ArrowLeft:-1,ArrowRight:1}[e.key];
  if (delta) { e.preventDefault(); buttons[(active+delta+buttons.length)%buttons.length].click(); buttons[active].focus(); }
};
document.addEventListener('visibilitychange',()=>{ if(document.hidden) running(false); });
running(false);
show(0);
