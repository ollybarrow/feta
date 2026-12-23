// The inset is the real WebGL viewport. Capture an assembled reference on
// demand so comparison needs no second scene, animation clock or GPU context.
function captureReference() {
  const previous=station;
  const view=views.get(previous);
  const oldMount=mounting, oldPresent=presenting;
  station='build';
  mounting=false;
  presenting=true;
  document.body.classList.add('present');
  document.body.dataset.station=station;
  selected=null;
  time=0;
  resetCamera();
  renderer(false,0,0,false,copyReference);
  station=previous;
  mounting=oldMount;
  presenting=oldPresent;
  restoreView(view);
}
// Fit all projected part bounds. Copying the whole portrait viewport would
// leave a landscape part tiny beneath the preview on a narrow phone.
function copyReference(project,dpr) {
  const still=$('still');
  let x0=Infinity,y0=Infinity,x1=-Infinity,y1=-Infinity;
  for(const p of parts) for(let i=0;i<8;i++) {
    const [x,y]=project(p.center.map((v,k)=>v+(i&(1<<k)?1:-1)*p.half[k]));
    x0=Math.min(x,x0); y0=Math.min(y,y0);
    x1=Math.max(x,x1); y1=Math.max(y,y1);
  }
  const pad=.09*Math.max(x1-x0,y1-y0);
  still.width=Math.max(1,Math.ceil(dpr*(x1-x0+2*pad)));
  still.height=Math.max(1,Math.ceil(dpr*(y1-y0+2*pad)));
  still.getContext('2d').drawImage(canvas,-dpr*(x0-pad),-dpr*(y0-pad));
}
function expandSimulation() {
  inset=false;
  markStation();
  canvas.focus({preventScroll:true,focusVisible:false});
  draw();
}
function shrinkSimulation() {
  const speed=playing;
  const activePull=pull;
  closeEditor();
  clearHover();
  saveView();
  playing=0;
  captureReference();
  playing=speed;
  pull=activePull;
  if(playing) pausedStep=null;
  inset=true;
  markStation();
  draw();
}
function miniControls() {
  const title=mounting?'Wall mount':'Assembly motion';
  const label=dropping()?pull.paused?'Resume':'Pause':playing?'Pause':pausedStep!==null?'Resume':
    mounting?actionText(payload,mountLabel()):time===count?'Assemble':'Disassemble';
  if($('simTitle').textContent!==title) $('simTitle').textContent=title;
  if($('miniPlay').textContent!==label) {
    $('miniPlay').lastElementChild.textContent=label;
    playIcon('miniPlay',label);
    $('simState').textContent=label==='Pause'?'Playing':label==='Resume'?'Paused':'Ready';
  }
}
$('miniPlay').onclick=()=>{
  if(mounting && !dropping() && !playing && pausedStep===null) mountAction(action);
  else watch.click();
};
$('miniReset').onclick=resetCamera;
$('miniRestart').onclick=()=>$('restart').click();
$('expandSim').onclick=expandSimulation;
$('returnBuild').onclick=()=>switchStation('build');
