// Ridge demonstrator, in metres relative to the floor. Two-link IK keeps feet
// planted and solves each arm from a board-local grip during the transfer.
function drawHandler(mesh,room,object,seconds) {
  mesh.reset?.();
  const s=room.size, origin=[room.x,room.floor,room.wall+.074*s];
  const world=a=>a.map((v,k)=>origin[k]+v*s);
  const board=object.map((v,k)=>(v-origin[k])/s);
  const tee='#f4f6fa', skin='#eef1f7', hair='#afb4c0', pants='#bdc2ce', shoes='#fafbff';
  const {sin,cos,PI}=Math;
  const offset=([a,b,c],x,y,z)=>[a+x,b+y,c+z];
  const along=(p,d,t)=>p.map((v,k)=>v+t*d[k]);
  const delta=(p,q)=>p.map((v,k)=>v-q[k]);
  const mix=(p,q,t)=>along(p,delta(q,p),t);
  const ball=(p,r,c)=>mesh.ball(world(p),r.map(v=>v*s),c);
  const rod=(a,b,r,c,t=r)=>mesh.rod(world(a),world(b),r*s,c,t*s);
  const oval=(a,b,w,d,c)=>mesh.ellipsoid(world(a),world(b),w*s,d*s,c);
  function smooth(t) {
    const u=Math.max(0,Math.min(1,t));
    return u*u*(3-2*u);
  }
  function joint(start,end,pole,a,b) {
    const d=delta(end,start), length=Math.hypot(...d);
    const axis=d.map(v=>v/length);
    const bend=along(pole,axis,-pole.reduce((sum,v,k)=>sum+v*axis[k],0));
    const reach=(a*a-b*b+length*length)/(2*length);
    const height=Math.sqrt(Math.max(0,a*a-reach*reach));
    return along(along(start,axis,reach),bend,height/Math.hypot(...bend));
  }

  // Six alternating steps, including the closing foot. Shift the pelvis
  // continuously over the support leg while the trailing foot clears the floor.
  const gait=Math.min(6,Math.max(0,(seconds-5.95)/.34));
  const stride=gait<1?gait*gait/2:gait>5?5-(6-gait)**2/2:gait-.5;
  const swing=sin(PI*gait), walk=smooth(gait)*smooth(6-gait);
  const drop=smooth(seconds/1.35)*(1-smooth((seconds-1.35)/1.0));
  const reach=smooth((seconds-2.5)/1.35)*(1-smooth((seconds-5.5)/.75));
  const hold=smooth((seconds-.12)/.92)*(1-smooth((seconds-5.64)/.52));
  const hip=[-.213*stride+.032*swing,.93-.40*drop-.039*swing*swing,
    .625+.303*stride+.218*drop-.04*reach];
  const rise=smooth((seconds-1.35)/.66)*(1-smooth((seconds-2.12)/.53));
  const tilt=.06+1.01*drop+.19*reach-.245*rise;
  const axis=[0,cos(tilt),-sin(tilt)];
  const spine=h=>along(hip,axis,h);
  // The shirt is lofted from elliptical sections so the hem, waist and
  // shoulder line follow the spine even in the deepest part of the squat.
  function shirt() {
    const rings=[[-.062,.189,.133],[.105,.169,.114],[.35,.18,.13],
      [.494,.212,.122],[.548,.198,.106],[.613,.086,.082],[.649,.08,.074]];
    let last;
    for(const [h,rx,rz] of rings) {
      const ring=[];
      for(let i=0;i<14;i++) {
        const phi=2*PI*i/14, z=rz*sin(phi);
        ring.push(world(offset(spine(h),rx*cos(phi),z*sin(tilt),z*cos(tilt))));
      }
      for(let i=0;i<14;i++) {
        const j=(i+1)%14;
        if(last) {
          mesh.tri(last[i],last[j],ring[j],tee);
          mesh.tri(last[i],ring[j],ring[i],tee);
        } else mesh.tri(world(spine(h)),ring[i],ring[j],tee);
      }
      last=ring;
    }
  }
  shirt();
  ball(hip,[.17,.139,.122],pants);
  const neck=spine(.614), nod=.21+.43*drop-.37*smooth((seconds-1.45)/1.2);
  const head=(y,z=0)=>offset(neck,0,y*cos(nod)+z*sin(nod),z*cos(nod)-y*sin(nod));
  rod(neck,head(.108),.065,skin);
  oval(head(.045,-.017),head(.278,-.017),.093,.105,skin);
  oval(head(.117,.006),head(.282,-.007),.099,.108,hair);
  ball(head(.145,-.117),[.016,.025,.018],skin);

  function leg(side) {
    let step=0, lift=0;
    for(let i=side===-1?0:1;i<6;i+=2) {
      const f=smooth(gait-i);
      step+=(Math.min(5,i+1)-step)*f;
      lift+=.08*sin(PI*f);
    }
    const ankle=[side*.115-.213*step,.078+lift,.625+.303*step];
    const hipJoint=offset(hip,side*.084,0,0);
    const knee=joint(hipJoint,ankle,[side*.001,0,-1],.445,.435);
    rod(hipJoint,knee,.098,pants,.078);
    ball(knee,[.078,.08,.081],pants);
    const shin=mix(knee,ankle,.36);
    rod(knee,shin,.078,pants,.081);
    rod(shin,ankle,.081,pants,.07);
    rod(mix(shin,ankle,.92),offset(ankle,0,-.021,0),.071,pants,.076);
    oval(offset(ankle,0,-.026,.077),offset(ankle,side*.039,-.026,-.202),.069,.052,shoes);
    ball(offset(ankle,0,-.022,.011),[.062,.056,.069],shoes);
  }

  function arm(side) {
    const shoulder=offset(spine(.516),side*.184,0,-.035*side*swing);
    const rest=offset(shoulder,side*.06,-.584+.024*walk,-.083+.12*side*swing);
    const target=offset(board,side*.18,.12962,-.091);
    let wrist=mix(rest,offset(target,-side*.004,.03138,.100),hold);
    const close=smooth((seconds-.72)/.27)*(1-smooth((seconds-1.04)/.31));
    const open=smooth((seconds-5.5)/.14)*(1-smooth((seconds-5.79)/.32));
    wrist[1]+=.074*sin(hold*PI)+.094*close+.145*open;
    wrist[0]-=side*.053*smooth((seconds-5.61)/.20)*(1-smooth((seconds-5.89)/.16));
    const span=delta(wrist,shoulder);
    // Avoid locking the elbow while the hands are still reaching down.
    wrist=along(shoulder,span,Math.min(1,.609/Math.hypot(...span)));
    const d=delta(wrist,shoulder);
    // Spread around the knees on the way down, tuck between the bindings
    // before the trailing edge rises above the elbows.
    const tuck=smooth((seconds-2.03)/.34)*(1-smooth((seconds-5.8)/.34));
    const flare=(.13+.33*drop)*(1-tuck)-.31*Math.hypot(d[1],d[2])*tuck;
    const elbow=joint(shoulder,wrist,[side*flare,d[2],-d[1]],.316,.301);
    ball(shoulder,[.067,.069,.069],tee);
    rod(shoulder,elbow,.067,tee,.055);
    ball(elbow,[.055,.055,.056],tee);
    const cuff=mix(elbow,wrist,.26);
    rod(elbow,cuff,.055,tee,.051);
    rod(mix(elbow,wrist,.17),cuff,.059,tee,.056);
    rod(cuff,wrist,.047,skin,.031);

    // Rotate the palm from hanging to overhand, then curl four fingers
    // behind the edge. The opposing thumb remains on the front face.
    const angle=hold*PI/2;
    const hand=(x,length,h)=>offset(wrist,side*x,
      -length*cos(angle)+h*sin(angle),-length*sin(angle)-h*cos(angle));
    oval(hand(0,-.023,0),hand(.004,.110,0),.043,.029,skin);
    for(let i=0;i<4;i++) {
      const x=.032-i*.019, base=hand(x,.067,0), tip=.069-.006*Math.abs(i-1);
      const knuckle=hand(x,.119,.005), bend=hold*PI/2;
      rod(base,knuckle,.011,skin,.01);
      rod(knuckle,hand(x,.119+tip*cos(bend),.005-tip*sin(bend)),.01,skin,.008);
    }
    rod(hand(-.037,.028,0),hand(-.043,.087,-.056),.015,skin,.011);
    return world(hand(.004,.100,-.03138));
  }
  const grips=[];
  for(const side of [-1,1]) {
    ball(offset(head(.139),side*.091,0,0),[.013,.025,.019],skin);
    leg(side);
    grips.push(arm(side));
  }
  mesh.finish?.();
  return {grips};
}
