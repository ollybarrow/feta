// Columns of a unit quaternion's rotation in world axes.
function rotationAxes([x,y,z,w]) {
  return [
    [1-2*(y*y+z*z),2*(x*y+z*w),2*(x*z-y*w)],
    [2*(x*y-z*w),1-2*(x*x+z*z),2*(y*z+x*w)],
    [2*(x*z+y*w),2*(y*z-x*w),1-2*(x*x+y*y)]
  ];
}

// Seed poses use the same column-major world matrix as the WebGL preview.
// The skew part and trace of the relative rotation give sin and cos even
// near a half-turn, where a cross product alone would vanish.
function seedOrientation(matrix,goal) {
  const target=rotationAxes(goal);
  const axes=[0,3,6].map(k => matrix.subarray(k,k+3));
  let dx=0,dy=0,dz=0,trace=0;
  for (const [i,[x,y,z]] of axes.entries()) {
    const [a,b,c]=target[i];
    dx+=y*c-z*b;
    dy+=z*a-x*c;
    dz+=x*b-y*a;
    trace+=x*a+y*b+z*c;
  }
  return {axes,angleError:Math.atan2(Math.hypot(dx,dy,dz),trace-1)*180/Math.PI};
}

// Keep both frames legible when zooming. Dashed goal rays extend past
// the solid tool axes so their alignment is visible on a successful solve.
function frameMarker(g,view,project,stroke) {
  const size=Math.min(56,.13*Math.min(g.canvas.clientWidth,g.canvas.clientHeight));
  const dot=(axis,v) => axis[0]*v[0]+axis[1]*v[1]+axis[2]*v[2];
  const labels=[];
  return (origin,axes,color,goal) => {
    const [x,y]=project(origin);
    const scale=size*(goal ? 1.6 : 1);
    g.save();
    g.textAlign='center';
    g.textBaseline='middle';
    g.font='700 12px system-ui';
    for (const [i,axis] of axes.entries()) {
      const a=scale*dot(axis,view.right), b=-scale*dot(axis,view.up);
      const length=Math.hypot(a,b);
      if (length<10) continue;
      const u=a/length,v=b/length;
      const tipX=x+a,tipY=y+b;
      g.setLineDash(goal ? [4,5] : []);
      g.beginPath();
      g.moveTo(x,y);
      g.lineTo(tipX,tipY);
      stroke(color,2.4);
      g.setLineDash([]);
      g.beginPath();
      g.moveTo(tipX-6*u+3*v,tipY-6*v-3*u);
      g.lineTo(tipX,tipY);
      g.lineTo(tipX-6*u-3*v,tipY-6*v+3*u);
      stroke(color,2.2);
      labels.push({x:tipX+10*u,y:tipY+10*v,text:'XYZ'[i],color});
    }
    if (!goal) {
      g.strokeStyle='#10171d';
      g.lineWidth=4;
      for (const l of labels) {
        g.fillStyle=l.color;
        g.strokeText(l.text,l.x,l.y);
        g.fillText(l.text,l.x,l.y);
      }
    }
    g.restore();
  };
}
