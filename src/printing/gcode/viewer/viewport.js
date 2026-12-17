'use strict';
const get = id => document.getElementById(id);
const {bed, layers, skipped, seconds, filament, warnings} = JSON.parse(get('data').textContent);
get('data').remove();
const canvas = get('canvas'), ctx = canvas.getContext('2d');
const total = layers.length;
const roles = ['Travel','Perimeter','Infill','Skin','Support','Skirt / brim','Other','Out of bed'];
const colours = ['#9aaec5','#61d7ff','#ffae5b','#4ae0b6','#c9a1ff','#fb82c0','#e6ecf5','#ff585d'];
const number = (n, decimals=0) => n == null ? '—' : n.toLocaleString('en-US', {maximumFractionDigits:decimals});
const time = Math.round(seconds || 0);
get('duration').textContent = time >= 3600 ? Math.floor(time/3600)+'h '+Math.floor(time/60%60)+'m' :
  time >= 60 ? Math.floor(time/60)+'m '+time%60+'s' : time ? time+'s' : '—';
get('bed').textContent = bed.map(n=>number(n,2)).join(' × ')+' mm';
get('filament').textContent = filament >= 1000 ? number(filament/1000,2)+' m' : number(filament,1)+' mm';
const legend = roles.map(name => {
  const row = document.createElement('div');
  row.className = 'legend';
  const swatch = document.createElement('i'), label = document.createElement('span'), value = document.createElement('span');
  label.textContent = name;
  row.append(swatch,label,value);
  get('legend').append(row);
  return {swatch,value};
});
let xmin = Infinity, ymin = Infinity, xmax = -Infinity, ymax = -Infinity, outside = false;
for(const layer of layers) {
  for(const [x,y,u,v,role] of layer.moves) {
    if(!role) continue;
    if(role===7) outside = true;
    xmin = Math.min(xmin,x,u); ymin = Math.min(ymin,y,v);
    xmax = Math.max(xmax,x,u); ymax = Math.max(ymax,y,v);
  }
}
const messages = [];
if(!total) messages.push('No printable layers found.');
if(outside) messages.push('Red segments extend outside the build volume.');
if(skipped) messages.push('Sampled preview. '+number(skipped)+' moves omitted.');
if(warnings) messages.push('See the inspection report for '+number(warnings)+' warning'+(warnings===1?'':'s')+'.');
if(messages.length) {
  get('notice').hidden = false;
  get('notice').textContent = messages.join(' ');
}
get('fit').disabled = !isFinite(xmin);
const slider = get('slider');
slider.max = Math.max(1,total);
slider.disabled = get('speed').disabled = get('play').disabled = total<2;
let index = 0, timer = null;
let w, h, dpr, s, ox, oy, frame;
const previous = document.createElement('canvas'), prev = previous.getContext('2d');
let cached = 0;
function redraw(reset=false) {
  if(reset || cached>index) {
    prev.setTransform(1,0,0,1,0,0);
    prev.clearRect(0,0,previous.width,previous.height);
    cached = 0;
  }
  if(!frame) frame = requestAnimationFrame(render);
}
function fit(model) {
  const [l,b,r,t] = model && isFinite(xmin) ? [xmin,ymin,xmax,ymax] : [0,0,bed[0],bed[1]];
  s = Math.min((w-74)/Math.max(.1,r-l),(h-122)/Math.max(.1,t-b),500);
  ox = (w-(r+l)*s)/2; oy = (h+(t+b)*s)/2+8;
  redraw(true);
}
function zoom(factor,x=w/2,y=h/2) {
  const next = Math.min(1000,Math.max(1e-5,s*factor));
  ox = x+(ox-x)*next/s; oy = y+(oy-y)*next/s;
  s = next;
  redraw(true);
}
new ResizeObserver(() => {
  const iw = canvas.clientWidth, ih = canvas.clientHeight;
  if(!iw || !ih) return;
  dpr = Math.min(2,devicePixelRatio || 1);
  canvas.width = previous.width = Math.round(iw*dpr);
  canvas.height = previous.height = Math.round(ih*dpr);
  if(w) {
    const ratio = Math.min((iw-74)/(w-74),(ih-122)/(h-122));
    ox = iw/2 + (ox-w/2)*ratio; oy = ih/2 + (oy-h/2)*ratio;
    s *= ratio;
    w = iw; h = ih;
    redraw(true);
  } else {
    w = iw; h = ih; fit(true);
  }
}).observe(canvas);
