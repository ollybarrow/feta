// This canvas is aligned to the orthographic viewport. Draw through the
// model so the user can see both paths when the target is inside a part.
function drawPaths(canvas,view,report,samples,index,paths,axes) {
  const g=canvas.getContext('2d'), w=canvas.clientWidth, h=canvas.clientHeight;
  g.setTransform(canvas.width/w,0,0,canvas.height/h,0,0);
  g.clearRect(0,0,w,h);
  const {focus,width,right,up}=view;
  const project=p => {
    const x=p[0]-focus[0],y=p[1]-focus[1],z=p[2]-focus[2];
    const d=a => (x*a[0]+y*a[1]+z*a[2])*w/width;
    return [w/2+d(right),h/2-d(up)];
  };
  const amber='#ffb064',mint='#75e6cf',ink='#10171d',red='#ff8064';
  function stroke(color,size) {
    g.lineWidth=size+2.5;
    g.strokeStyle='#0c111ada';
    g.stroke();
    g.lineWidth=size;
    g.strokeStyle=color;
    g.stroke();
  }
  function path(points,color,size,dashes=[]) {
    g.setLineDash(dashes);
    g.beginPath();
    for (const p of points) g.lineTo(...project(p));
    stroke(color,size);
    g.setLineDash([]);
  }
  function dot(point,r,color,fill) {
    g.beginPath();
    g.arc(...project(point),r,0,2*Math.PI);
    if (fill) {
      g.fillStyle=fill;
      g.fill();
    }
    stroke(color,2);
  }
  g.lineJoin=g.lineCap='round';
  const {actual,error}=samples[index], {target}=report.samples[index];
  if (paths) {
    path(samples.map(s => s.actual),'#75e6cf77',1.5);
    path(report.targets.map(t => t.slice(1)),amber,2,[5,6]);
    path(samples.slice(0,index+1).map(s => s.actual),mint,2.6);
    for (const t of report.targets) dot(t.slice(1),4,amber,ink);
    if (error>report.tolerance) path([target,actual],red,2.2,[4,5]);
  }
  if (axes) {
    const draw=frameMarker(g,view,project,stroke);
    draw(target,rotationAxes(report.samples[index].targetOrientation),amber,true);
    draw(actual,samples[index].axes ?? rotationAxes(samples[index].actualOrientation),mint,false);
  }
  dot(target,11,amber);
  dot(actual,5,'#fff',mint);
}
