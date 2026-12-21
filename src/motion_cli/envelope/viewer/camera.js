// Both layers use this orthographic camera. Keep the envelope static while
// the rig plays so the grid needs redrawing only on view or section changes.
function createStage({scene,plan,report,blocks},$) {
  const owners=new Map();
  for (const j of plan.joints) for (const part of j.parts) owners.set(part.slice(5),j.id);
  const rig=compileRig(plan);
  const geometry=createGeometry(scene,(part,pose) => pose.get(owners.get(part.name))?.matrix);
  const stage=$('stage'), model=$('model'), envelope=$('envelope');
  const draw=createRenderer(model,scene,geometry);
  const shell=createShell(envelope,blocks,report);
  const dot=(a,b) => a[0]*b[0]+a[1]*b[1]+a[2]*b[2];
  let frame=rig.pose(0),yaw=15,pitch=48,focus,width,baseWidth,drag;
  function camera() {
    const a=yaw*Math.PI/180, b=pitch*Math.PI/180;
    const sy=Math.sin(a), cy=Math.cos(a), sp=Math.sin(b), cp=Math.cos(b);
    return {focus,width,right:[cy,0,-sy],up:[-sy*sp,cp,-cy*sp],toward:[sy*cp,sp,cy*cp]};
  }
  function paint() {
    if (!model.hidden) draw({view:camera(),frame,aspect:model.width/model.height});
  }
  function render() {
    const view=camera();
    if (!envelope.hidden) shell(view,$('cut').valueAsNumber,!model.hidden);
    paint();
    [...$('compass').children].forEach((g,i) => {
      const x=view.right[i], y=-view.up[i];
      g.style.visibility=Math.hypot(x,y)<.25 ? 'hidden' : 'visible';
      g.firstElementChild.setAttribute('x2',x*23);
      g.firstElementChild.setAttribute('y2',y*23);
      g.lastElementChild.setAttribute('x',x*32);
      g.lastElementChild.setAttribute('y',y*32);
    });
  }
  function fit() {
    const view=camera(), axes=[view.right,view.up,view.toward];
    const lo=[Infinity,Infinity,Infinity], hi=[-Infinity,-Infinity,-Infinity];
    function include(center,half,m) {
      axes.forEach((axis,i) => {
        const c=dot(axis,center);
        let r=0;
        for (let k=0;k<3;k++) r+=half[k]*Math.abs(m ? dot(axis,m.subarray(3*k)) : axis[k]);
        lo[i]=Math.min(lo[i],c-r);
        hi[i]=Math.max(hi[i],c+r);
      });
    }
    for (const [min,max] of blocks)
      include(min.map((n,i) => (max[i]+n)/2),min.map((n,i) => (max[i]-n)/2));
    if (!model.hidden) for (const part of scene.parts) {
      const m=geometry.pose(part,frame);
      const [x,y,z]=part.center;
      const center=[0,1,2].map(i => m[i]*x+m[i+3]*y+m[i+6]*z+m[i+9]);
      include(center,part.half,m);
    }
    focus=[0,1,2].map(k => axes.reduce((sum,axis,i) => sum+axis[k]*(hi[i]+lo[i])/2,0));
    baseWidth=width=1.14*Math.max(hi[0]-lo[0],(hi[1]-lo[1])*model.width/model.height);
    render();
  }
  function resize() {
    const ratio=Math.min(devicePixelRatio,2,2048/Math.max(1,stage.clientWidth,stage.clientHeight));
    const w=Math.max(1,Math.round(stage.clientWidth*ratio));
    const h=Math.max(1,Math.round(stage.clientHeight*ratio));
    if (w===model.width && h===model.height && width) return;
    for (const canvas of [model,envelope]) {
      canvas.width=w;
      canvas.height=h;
    }
    fit();
  }
  stage.onpointerdown=e => {
    if (drag || e.button!==0) return;
    stage.setPointerCapture(e.pointerId);
    drag={id:e.pointerId,x:e.clientX,y:e.clientY,yaw,pitch,pan:e.shiftKey,view:camera()};
  };
  stage.onpointermove=e => {
    if (drag?.id!==e.pointerId) return;
    const dx=e.clientX-drag.x, dy=e.clientY-drag.y;
    if (drag.pan) {
      const v=drag.view;
      focus=v.focus.map((n,i) => n+(-dx*v.right[i]+dy*v.up[i])*width/stage.clientWidth);
    } else {
      yaw=drag.yaw-dx*200/stage.clientWidth;
      pitch=Math.min(90,Math.max(-90,drag.pitch+dy*150/stage.clientHeight));
    }
    render();
  };
  stage.onlostpointercapture=e => { if (drag?.id===e.pointerId) drag=null; };
  stage.addEventListener('wheel',e => {
    e.preventDefault();
    const scale=Math.exp(.0015*e.deltaY*(e.deltaMode ? 16 : 1));
    width=Math.max(baseWidth*.001,Math.min(baseWidth*10,width*scale));
    render();
  },{passive:false});
  $('fit').onclick=fit;
  for (const [id,a,b] of [['top',0,90],['side',90,0],['iso',15,48]]) {
    $(id).onclick=() => { yaw=a; pitch=b; fit(); };
  }
  resize();
  new ResizeObserver(resize).observe(stage);
  return {fit,render,seek(t) { frame=rig.pose(t); paint(); }};
}
