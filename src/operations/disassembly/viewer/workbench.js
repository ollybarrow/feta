// Project each part only when it first becomes visible. The inspection row
// and the parts drawer share a lighting cache, independent of the WebGL pose.
const tray=$('partsPanel'), narrow=matchMedia('(max-width:740px), (max-height:480px)');
const tileObserver=new IntersectionObserver(entries=>{
  for(const {target,isIntersecting} of entries) if(isIntersecting) {
    thumbnail(target.modelPart,target);
    tileObserver.unobserve(target);
  }
});
function makeTile(p) {
  const tile=document.createElement('canvas');
  tile.className='tile';
  tile.setAttribute('aria-hidden','true');
  tile.modelPart=p;
  tileObserver.observe(tile);
  return tile;
}
function setTray(open) {
  clearHover();
  tray.hidden=!open;
  $('toggleParts').setAttribute('aria-expanded',open);
  if(open && narrow.matches) closeEditor();
  draw();
}
narrow.addEventListener('change',()=>setTray(!narrow.matches));
$('toggleParts').onclick=()=>setTray(tray.hidden);
$('hideParts').onclick=()=>{
  setTray(false);
  $('toggleParts').focus();
};
$('partFilter').oninput=e=>{
  const query=e.target.value.trim().toLowerCase();
  for(const p of parts) p.entry.hidden=!p.name.toLowerCase().includes(query);
  $('noParts').hidden=parts.some(p=>!p.entry.hidden);
};
function buildPalette() {
  $('project').textContent=name;
  $('partTotal').textContent=parts.length;
  $('filterBox').hidden=parts.length<5;
  for(const p of parts) {
    const row=document.createElement('button');
    row.title=p.name;
    row.innerHTML='<span></span><i class="swatch"></i>';
    row.firstChild.textContent=p.name;
    row.lastChild.style.backgroundColor=p.color;
    row.prepend(makeTile(p));
    p.entry=row;
    p.row.children[1].before(makeTile(p));
    row.onpointerenter=e=>{
      if(e.pointerType!=='mouse' || !editor.hidden || rotating) return;
      clearHover();
      hoverPart=p;
      draw();
    };
    row.onpointerleave=()=>{clearHover();draw()};
    row.onclick=()=>{
      if(narrow.matches) setTray(false);
      if(rowEdit) chooseRowPart(p);
      else pickPart(p);
    };
    $('partList').append(row);
  }
  setTray(!narrow.matches);
}
function selectEntry() {
  for(const p of parts) p.entry.setAttribute('aria-pressed',p===selected);
  if(selected && !selected.entry.hidden && !tray.hidden)
    selected.entry.scrollIntoView({block:'nearest'});
}

const finishes=['black','silver','white','brass','orange','red','teal','blue','purple'];
for(const finish of finishes) {
  const button=document.createElement('button');
  button.type='button';
  button.title=finish[0].toUpperCase()+finish.slice(1);
  button.setAttribute('aria-label','Preview '+finish);
  button.style.setProperty('--finish',colours.get(finish));
  button.onclick=()=>{
    request.value=finish;
    request.dispatchEvent(new Event('input'));
    editor.requestSubmit();
  };
  $('finishes').append(button);
}
function showFinish(color) {
  $('sample').style.backgroundColor=color;
  for(const button of $('finishes').children)
    button.setAttribute('aria-pressed',button.style.getPropertyValue('--finish')===color.toUpperCase());
}
function refreshTiles(p,color) {
  p.entry.lastChild.style.backgroundColor=color;
  const tile=$('checkList').children[checks.findIndex(c=>c.name===p.name)]?.firstChild;
  if(tile?.tile) thumbnail(p,tile);
  for(const tile of [p.entry.firstChild,p.row.querySelector('canvas')])
    if(tile.tile) thumbnail(p,tile);
}
$('zoomIn').onclick=()=>magnify(1.25);
$('zoomOut').onclick=()=>magnify(.8);
$('fit').onclick=()=>{
  cameraChanged();
  panX=panY=0;
  zoom=1;
  draw();
};
const axisButtons=$('compass').querySelectorAll('button');
const axisLines=$('compass').querySelectorAll('line');
axisButtons.forEach((button,i)=>{
  button.onclick=()=>{
    $('fit').click();
    yaw=i===0?Math.PI/2:0;
    pitch=i===1?Math.PI/2:0;
  };
});
function showCompass([right,up]) {
  axisButtons.forEach((button,i)=>{
    const x=44+right[i]*29, y=44-up[i]*29;
    button.style.left=x+'px';
    button.style.top=y+'px';
    const line=axisLines[i];
    line.setAttribute('x2',x);
    line.setAttribute('y2',y);
  });
}
function playIcon(id,verb) {
  const path=verb==='Pause'?'M5 4h5v16H5zM14 4h5v16h-5z':
    verb==='Replay'?'M4 10a8 8 0 1 1 1 7M4 4v6h6':'M6 4l13 8-13 8Z';
  $(id).querySelector('path').setAttribute('d',path);
  $(id).querySelector('svg').style.fill=verb==='Replay'?'none':'currentColor';
}
new ResizeObserver(()=>{
  const h=$('guide').offsetHeight;
  if(h) document.body.style.setProperty('--guide-height',h+'px');
}).observe($('guide'));

// The pointer anchor already passed the visible-surface pick. Hover is
// transient and must never become a saved edit coordinate on the part.
const tag=$('partTag'), tagLabel=tag.lastElementChild;
let tagged=null;
function clearTag() {
  tagged?.entry.classList.remove('targeted');
  tagged=null;
  tag.hidden=true;
}
function tagPart(p,x,y) {
  if(!p) return clearTag();
  if(tagged!==p) {
    clearTag();
    tagged=p;
    p.entry.classList.add('targeted');
    tagLabel.firstChild.textContent=p.name;
    const size=p.half.map(v=>Number((v*2000).toPrecision(5)));
    tagLabel.lastChild.textContent=size.join(' × ')+' mm';
    tag.hidden=false;
  }
  const rect=canvas.getBoundingClientRect();
  const w=tagLabel.offsetWidth, h=tagLabel.offsetHeight;
  // Put the label outside the silhouette whenever that side has room.
  const prefer=x<rect.left+rect.width/2 ? -1 : 1;
  const space=prefer<0 ? x-rect.left : rect.right-x;
  const side=space>w+100 ? prefer : -prefer;
  const bend=x+side*58, end=bend+side*32;
  const left=clamp(end-(side<0?w:0),rect.left+8,rect.right-w-8);
  const top=y-60-h>rect.top+12 ? y-60-h : y+60;
  tagLabel.style.left=left+'px';
  tagLabel.style.top=top+'px';
  const [line,dot]=tag.firstElementChild.children;
  line.setAttribute('d','M'+x+' '+y+' L'+bend+' '+(top+h/2)+' H'+(left+w/2));
  dot.setAttribute('cx',x);
  dot.setAttribute('cy',y);
}
