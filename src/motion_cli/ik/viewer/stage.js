function motionStage({scene,report},$,geometry,tracks) {
  const stage=$('stage'), model=$('model'), trail=$('trails');
  const draw=createRenderer(model,scene,geometry);
  const dot=(a,b) => a[0]*b[0]+a[1]*b[1]+a[2]*b[2];
  let yaw=17, pitch=42, focus, width, baseWidth, drag;
  let track=tracks.solved, index=0, frame=track.rig.pose(0);
  let paths=true, axes=!!report.orientations;
  function camera() {
    const a=yaw*Math.PI/180, b=pitch*Math.PI/180;
    const sy=Math.sin(a), cy=Math.cos(a), sp=Math.sin(b), cp=Math.cos(b);
    return {focus,width,right:[cy,0,-sy],up:[-sy*sp,cp,-cy*sp],toward:[sy*cp,sp,cy*cp]};
  }
  function render() {
    const view=camera();
    draw({view,frame,aspect:model.width/model.height});
    if (!trail.hidden) drawPaths(trail,view,report,track.samples,index,paths,axes);
  }
  function fit() {
    const view=camera(), axes=[view.right,view.up,view.toward];
    const lo=[Infinity,Infinity,Infinity], hi=[-Infinity,-Infinity,-Infinity];
    function include(center,half,m) {
      axes.forEach((axis,i) => {
        const c=dot(axis,center);
        let r=0;
        if (half) for (let k=0;k<3;k++) r+=half[k]*Math.abs(dot(axis,m.subarray(3*k)));
        lo[i]=Math.min(lo[i],c-r);
        hi[i]=Math.max(hi[i],c+r);
      });
    }
    // Keep both paths in shot even when their starting poses differ.
    for (const {samples} of Object.values(tracks)) for (const s of samples) include(s.actual);
    for (const s of report.samples) include(s.target);
    function includeModel(pose) {
      for (const part of scene.parts) {
        const m=geometry.pose(part,pose);
        const [x,y,z]=part.center;
        include([0,1,2].map(i => m[i]*x+m[i+3]*y+m[i+6]*z+m[i+9]),part.half,m);
      }
    }
    includeModel(frame);
    // A stationary tip can hide a wide sweep of the body. Bound the number
    // of part projections on resize and always include the current pose.
    if (report.orientations) {
      const last=report.samples.length-1;
      const steps=Math.max(1,Math.min(last,120,Math.floor(16000/scene.parts.length)));
      for (const {rig} of Object.values(tracks)) {
        for (let i=0;i<=steps;i++) {
          includeModel(rig.pose(report.samples[Math.round(i*last/steps)].time));
        }
      }
    }
    focus=[0,1,2].map(k => axes.reduce((sum,axis,i) => sum+axis[k]*(hi[i]+lo[i])/2,0));
    baseWidth=width=1.23*Math.max(1e-12,hi[0]-lo[0],(hi[1]-lo[1])*model.width/model.height);
    render();
  }
  function resize() {
    const ratio=Math.min(devicePixelRatio,2,2048/Math.max(1,stage.clientWidth,stage.clientHeight));
    const w=Math.max(1,Math.round(stage.clientWidth*ratio));
    const h=Math.max(1,Math.round(stage.clientHeight*ratio));
    if (w===model.width && h===model.height && width) return;
    for (const canvas of [model,trail]) {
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
    const factor=Math.exp(.0015*e.deltaY*(e.deltaMode ? 16 : 1));
    width=Math.max(baseWidth*.001,Math.min(baseWidth*10,width*factor));
    render();
  },{passive:false});
  $('fit').onclick=fit;
  for (const [id,a,b] of [['top',0,90],['side',90,0],['iso',17,42]]) {
    $(id).onclick=() => { yaw=a; pitch=b; fit(); };
  }
  function toggle(id,on) {
    trail.hidden=$('legend').hidden=!paths && !axes;
    $(id).setAttribute('aria-pressed',on);
    render();
  }
  $('guides').onclick=() => toggle('guides',paths=!paths);
  if (axes) $('axes').onclick=() => toggle('axes',axes=!axes);
  resize();
  new ResizeObserver(resize).observe(stage);
  return (next,i) => {
    track=next;
    index=i;
    frame=track.rig.pose(report.samples[i].time);
    render();
    return frame;
  };
}
