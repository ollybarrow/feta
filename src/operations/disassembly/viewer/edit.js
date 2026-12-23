// Keep editable scene geometry separate from the posed WebGL vertex stream.
const editor=$('editor'), request=$('request'), chooser=$('partName');
const originals=new Map(source.parts.map(p=>[p.name,p]));
const edits=[];
let pending=null;
for(const p of parts) chooser.add(new Option(p.name,p.name));

function paint(p,color) {
  p.rgb=[1,3,5].map(i=>parseInt(color.slice(i,i+2),16)/255);
  p.row.querySelector('.swatch').style.backgroundColor=color;
  refreshTiles(p,color);
  if(selected===p) showFinish(color);
  draw();
}
function discard() {
  if(pending) paint(selected,selected.color);
  pending=null;
  $('try').textContent='Preview';
  $('saveScene').disabled=false;
  $('back').disabled=!edits.length;
  $('note').textContent='Preview a colour or save a request for your agent.';
}
function closeEditor() {
  discard();
  if(!editor.hidden) {
    if(editor.contains(document.activeElement)) canvas.focus({preventScroll:true});
    editor.hidden=true;
    draw();
  }
}
function openEditor(p) {
  if(!p) return;
  discard();
  clearHover();
  setSpin(false);
  pausedStep=null;
  playing=0;
  selected=p;
  chooser.value=p.name;
  request.value='';
  if(station==='build' && narrow.matches) setTray(false);
  showFinish(p.color);
  editor.hidden=false;
  editor.style.left='6px';
  editor.style.top='50px';
  update();
  request.focus({preventScroll:true});
}
$('change').onclick=()=>openEditor(activePart()||parts[0]);
$('dismiss').onclick=closeEditor;
chooser.onchange=()=>openEditor(lookup.get(chooser.value));
request.oninput=()=>{discard();draw()};

// Deliberately narrow. Geometry requests remain explicit instructions for an agent.
const colours=new Map(Object.entries({
  black:'#1B1B1B',white:'#FFFFFF',red:'#DC4334',green:'#178153',blue:'#2372E8',
  orange:'#F06939',teal:'#197477',yellow:'#FFCF46',pink:'#FD8CA7',purple:'#7949C3',
  silver:'#BEC4CA',gold:'#DBA340',brass:'#D8AB5D',copper:'#CB7343',grey:'#808080',gray:'#808080'
}));
function previewColour(text) {
  const value=text.trim().toLowerCase().replace(/[.!]$/,'')
    .replace(/^(?:make|paint|change|set|colou?r) (?:it |this )?(?:to )?/,'');
  return /^#[a-f0-9]{6}$/.test(value)?value.toUpperCase():colours.get(value);
}
editor.onsubmit=e=>{
  e.preventDefault();
  if(!pending) {
    const color=previewColour(request.value);
    if(!color) {
      $('note').textContent='Try “make this blue” or #RRGGBB. For other edits, save a request.';
    } else if(color===selected.color.toUpperCase()) {
      $('note').textContent='This part already has that colour.';
    } else {
      pending=color;
      paint(selected,pending);
      $('try').textContent='Apply';
      $('note').textContent='Preview '+selected.color+' → '+pending+'. Close to discard.';
      $('back').disabled=$('saveScene').disabled=true;
    }
  } else {
    const part=originals.get(selected.name);
    edits.push({p:selected,color:selected.color,original:part.color});
    part.color=selected.color=pending;
    pending=null;
    request.value='';
    discard();
    $('note').textContent='Applied to this part. Save scene to keep your edit.';
  }
  draw();
};
$('back').onclick=()=>{
  const edit=edits.pop();
  if(!edit) return;
  const part=originals.get(edit.p.name);
  if(edit.original===undefined) delete part.color;
  else part.color=edit.original;
  edit.p.color=edit.color;
  paint(edit.p,edit.color);
  openEditor(edit.p);
  $('note').textContent='Colour restored.';
};
function download(filename,data) {
  const blob=new Blob([JSON.stringify(data)],{type:'application/json'});
  const a=document.createElement('a');
  a.href=URL.createObjectURL(blob);
  a.download=filename;
  a.click();
  setTimeout(()=>URL.revokeObjectURL(a.href),30000);
}
$('saveScene').onclick=()=>download('scene.json',source);
$('handoff').onclick=()=>{
  const instruction=request.value.trim();
  if(!instruction) {
    $('note').textContent='Describe the change first.';
    request.focus();
  } else {
    download('change-request.json',{
      scene:source.name,part:selected.name,instruction,
      pointM:selected.pin||selected.center,pointSource:selected.measurement?'measuredSurface':selected.pin?'pickedSurface':'boundsCenter',
      surfaceCheck:selected.measurement,
      lockParts:parts.filter(p=>p!==selected).map(p=>p.name)
    });
    $('note').textContent='Share the request and saved scene with your agent. No automatic execution.';
  }
  draw();
};
