function bedGrid() {
  const step0 = 10**Math.floor(Math.log10(68/s));
  const step = [1,2,5,10].find(n => n*step0*s >= 64)*step0;
  get('unit').textContent = number(step,4)+' mm';
  get('ruler').style.width = step*s+'px';
  const right = ox+bed[0]*s, top = oy-bed[1]*s;
  ctx.fillStyle = '#141f2a';
  ctx.fillRect(ox,top,right-ox,oy-top);
  ctx.strokeStyle = '#536578';
  ctx.lineWidth = 1.5;
  ctx.strokeRect(ox,top,right-ox,oy-top);
  ctx.font = '11px ui-monospace,monospace';
  ctx.lineWidth = 1;
  for(const axis of [0,1]) {
    const first = axis ? (oy-h)/s : -ox/s;
    const last = axis ? oy/s : (w-ox)/s;
    const lo = Math.ceil(Math.max(0,first)*5/step);
    const hi = Math.floor(Math.min(bed[axis],last)*5/step);
    for(let tick=0; tick<2048 && lo+tick<=hi; tick++) {
      const i = lo+tick;
      const value = i*step/5;
      const pixel = Math.round(axis ? oy-value*s : ox+value*s)+.5;
      ctx.beginPath();
      if(axis) { ctx.moveTo(ox,pixel); ctx.lineTo(right,pixel); }
      else { ctx.moveTo(pixel,oy); ctx.lineTo(pixel,top); }
      ctx.strokeStyle = i%5 ? '#1e2a37' : '#2b3b4b';
      ctx.stroke();
      if(i%5) continue;
      ctx.fillStyle = '#8398ab';
      ctx.textAlign = axis ? 'right' : 'center';
      const text = number(value,4);
      if(axis) {
        if(pixel>34 && pixel<h-26) ctx.fillText(text,Math.max(34,ox-7),pixel+4);
      } else {
        const y = Math.min(h-10,oy+18);
        if(pixel>46 && pixel<w-14 && (y<h-54 || pixel<w-step*s-48)) ctx.fillText(text,pixel,y);
      }
    }
  }
  ctx.fillStyle = '#a9bbca';
  ctx.textAlign = 'left';
  ctx.fillText('Y ↑',14,24);
  ctx.fillText('X →',14,h-10);
}

function paths(context, moves, background) {
  context.setTransform(dpr*s,0,0,-dpr*s,dpr*ox,dpr*oy);
  context.lineCap = context.lineJoin = 'round';
  context.lineWidth = Math.min(8,Math.max(1.7,.4*s))/s;
  if(background) {
    context.beginPath();
    for(const [x,y,u,v,role] of moves) {
      if(role) { context.moveTo(x,y); context.lineTo(u,v); }
    }
    context.strokeStyle = '#374959';
    context.stroke();
    return;
  }
  const counts = roles.map(()=>0);
  const paths = roles.map(()=>new Path2D());
  for(const [x,y,u,v,role] of moves) {
    if(!role && !get('travel').checked) continue;
    counts[role]++;
    paths[role].moveTo(x,y);
    paths[role].lineTo(u,v);
  }
  for(let i=0; i<roles.length; i++) {
    const color = i && i<7 && !get('colours').checked ? colours[1] : colours[i];
    legend[i].swatch.style.background = i ? color : 'none';
    legend[i].value.textContent = number(counts[i]);
    if(!counts[i]) continue;
    context.save();
    if(!i) {
      context.lineWidth = 1/s;
      context.globalAlpha = .65;
      context.setLineDash([4/s,5/s]);
    }
    context.strokeStyle = color;
    context.stroke(paths[i]);
    context.restore();
  }
}
function render() {
  frame = null;
  if(!w) return;
  ctx.setTransform(dpr,0,0,dpr,0,0);
  ctx.clearRect(0,0,w,h);
  bedGrid();
  if(get('previous').checked) {
    while(cached<index) paths(prev,layers[cached++].moves,true);
    ctx.setTransform(1,0,0,1,0,0);
    ctx.drawImage(previous,0,0);
  }
  paths(ctx,layers[index]?.moves || [],false);
}
