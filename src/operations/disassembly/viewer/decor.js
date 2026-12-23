// Display-only furniture. The y-up room is measured from the floor and mounting wall.
function furnishRoom(mesh,room) {
  const {x,floor,wall,size}=room, tau=2*Math.PI;
  const world=([a,b,c])=>[x+a*size,floor+b*size,wall+c*size];
  const tri=(a,b,c,tint)=>mesh.tri(world(a),world(b),world(c),tint);
  const box=(center,dims,tint)=>mesh.box(world(center),dims.map(d=>d*size),tint);
  const rod=(a,b,r,tint,end=r)=>mesh.rod(world(a),world(b),r*size,tint,end*size);
  const quad=(a,b,c,d,tint)=>{tri(a,b,c,tint); tri(c,d,a,tint)};
  const arc=(n,f)=>Array.from({length:n},(_,i)=>f(tau*i/n,i));
  const oak='#bd8e60', edge='#805237', linen='#fff8ea', ink='#333a38';

  // Each wall has a local drawing plane. Positive depth goes into the room.
  function panel(u,v,left=false,rear=false) {
    const p=(a,b,z)=>left?[-3+z,v+b,u+a]:[u+a,v+b,rear?5-z:z];
    function rect(a,b,z,w,h,d,tint) {
      box(p(a,b,z),left?[d,h,w]:[w,h,d],tint);
    }
    function oval(a,b,z,rx,ry,tint,half=false) {
      arc(32,(t,i)=>{
        if(!half || i<16) {
          const at=angle=>p(a+rx*Math.cos(angle),b+ry*Math.sin(angle),z);
          tri(p(a,b,z),at(t),at(t+tau/32),tint);
        }
      });
    }
    return {p,rect,oval};
  }

  // Print on a cream mat, with two sprigs in front of a rising sun.
  const art=panel(1.322,1.57);
  art.rect(0,0,.015,.53,.68,.028,linen);
  for(const side of [-1,1]) {
    art.rect(0,side*.34,.024,.55,.018,.048,oak);
    art.rect(side*.265,0,.024,.018,.662,.048,oak);
    art.rect(side*.254,0,.037,.004,.662,.006,edge);
  }
  art.rect(0,0,.030,.42,.54,.001,'#f1e3c9');
  art.oval(.053,.073,.032,.12,.12,'#e79c55');
  art.oval(-.059,-.174,.033,.126,.11,'#c95635',true);
  for(const [dx,dy,n,tint] of [[-.014,.042,9,'#244f40'],[.013,.032,8,'#69834e']]) {
    const sprig=(t,r=0,z=0)=>art.p(.01+dx*t*t/10+r,-.222+dy*t,.035+dx*.1+z);
    for(let j=0;j<n;j++) {
      quad(sprig(j,-.002),sprig(j,.002),sprig(j+1,.002),sprig(j+1,-.002),tint);
      const s=j%2?1:-1, r=s*(.054-.002*j);
      quad(sprig(j+1,0,.001),sprig(j+1.15,r*.66,.001),
           sprig(j+2,r,.001),sprig(j+1.68,r*.20,.001),tint);
    }
  }
  const mirror=panel(-1.94,1.46);
  rod(mirror.p(0,0,0),mirror.p(0,0,.032),.263,edge);
  mirror.oval(0,0,.034,.26,.26,oak);
  mirror.oval(0,0,.036,.243,.243,'#67797b');

  // Slatted ash seat with splayed legs, stretchers and darker end grain.
  const bench=-1.77;
  for(let i=0;i<6;i++) {
    const z=.081+i*.066;
    box([bench,.43,z],[1.16,.04,.065],['#cea171','#c39568','#c79b70'][i%3]);
    box([bench+.58,.43,z],[.002,.04,.065],'#ac7b50');
  }
  for(const side of [-1,1]) {
    const foot=bench+side*.51;
    for(const end of [-1,1]) {
      rod([foot,.004,.245+end*.183],[bench+side*.468,.414,.245+end*.146],.014,oak,.023);
    }
    box([foot-side*.016,.152,.245],[.024,.028,.34],edge);
  }
  box([bench,.152,.245],[.988,.027,.028],oak);

  // Shape soft objects by joining horizontal sections with rounded corners.
  function form(cx,cz,n,rings,power=.57) {
    const curve=t=>Math.sign(t)*Math.abs(t)**power;
    let prev;
    for(const [y,w,d,tint,shift=0] of rings) {
      const ring=arc(n,t=>[cx+w*curve(Math.cos(t)),y,cz+shift+d*curve(Math.sin(t))]);
      if(prev) for(let i=0;i<n;i++) {
        const j=(i+1)%n;
        quad(prev[i],ring[i],ring[j],prev[j],tint);
      }
      prev=ring;
    }
  }
  const pack=-2.034, saffron='#d48b26', leather='#623722';
  form(pack,.24,16,[
    [.45,.127,.085],[.472,.15,.10,leather],[.512,.154,.105,'#844923'],
    [.65,.144,.098,saffron],[.737,.123,.084,saffron],[.786,.081,.064,'#e59f35'],
    [.807,0,0,'#e6a132']
  ]);
  box([pack,.572,.355],[.215,.124,.076],'#c97e1e');
  box([pack,.611,.395],[.21,.008,.005],leather);
  box([pack+.08,.599,.401],[.008,.025,.006],ink);
  box([pack,.698,.339],[.047,.03,.005],leather);
  for(const side of [-1,1]) {
    rod([pack+side*.073,.494,.18],[pack+side*.113,.625,.089],.017,leather);
    rod([pack+side*.113,.625,.089],[pack+side*.064,.761,.197],.017,leather);
    rod([pack+side*.032,.786,.24],[pack+side*.023,.84,.24],.006,leather);
  }
  rod([pack-.023,.84,.24],[pack+.023,.84,.24],.006,leather);
  for(const a of [-1.79,-1.667]) {
    form(a,.495,12,[
      [.002,.046,.13],[.013,.052,.138,linen],[.027,.052,.138,'#e9ddc6'],
      [.051,.049,.135,'#314c74'],[.068,.045,.12,'#345780',-.012],
      [.101,.042,.074,'#2e476c',-.057],[.105,.029,.048,'#6d8fab',-.073],
      [.091,0,0,ink,-.073]
    ]);
    for(let i=0;i<4;i++) box([a,.102-i*.006,.512+i*.018],[.058,.006,.006],linen);
  }

  // Stoneware planter, dark soil and arching leaves with a folded midrib.
  const pot=-2.622;
  form(pot,.443,24,[
    [0,.126,.126],[.038,.148,.148,'#bd925b'],[.245,.159,.159,'#dbad71'],
    [.254,.163,.163,'#edc98d'],[.27,.161,.161,'#aa7c49'],[.272,.147,.147,'#dcaf74'],
    [.257,0,0,'#543c2d']
  ],1);
  for(let i=0;i<19;i++) {
    const t=i*2.39996, r=.21+.113*Math.sin(i*1.94), h=.736+.28*Math.cos(i*2.63);
    const leaf=(d,y,w)=>[pot+d*Math.cos(t)-w*Math.sin(t),y,.443+d*Math.sin(t)+w*Math.cos(t)];
    const color=['#345435','#537139','#718945'][i%3];
    quad(leaf(.042,.26,-.004),leaf(.042,.26,.004),leaf(r*.48,h,.004),leaf(r*.48,h,-.004),color);
    let prev;
    for(let j=0;j<=5;j++) {
      const f=j/5, w=.076*Math.sin(Math.PI*f), y=h+f*(.29-.334*f);
      const row=[-1,0,1].map(s=>leaf(r*.48+.21*f,y+Math.abs(s)*w*.38,w*s));
      if(prev) for(let k=0;k<2;k++) quad(prev[k],prev[k+1],row[k+1],row[k],color);
      prev=row;
    }
  }

  // Recessed casements with layered distant hills, mullions and a radiator.
  function windowBay(u,left) {
    const {p,rect,oval}=panel(u,1.59,left,!left);
    rect(0,0,.014,1.61,1.54,.024,'#bce0ee');
    oval(.42,.362,.028,.14,.14,'#fff8d4');
    for(let i=0;i<3;i++) {
      const z=.03+i*.002;
      const hill=a=>p(a,-.23-i*.125+.115*Math.cos(a*4+i*3),z);
      for(let j=0;j<16;j++) {
        const a=j*.1-.8, b=a+.1;
        quad(hill(a),hill(b),p(b,-.74,z),p(a,-.74,z),['#a6bea1','#8ba16b','#abc677'][i]);
      }
    }
    for(const side of [-1,1]) {
      rect(side*.81,0,.053,.067,1.64,.104,linen);
      rect(0,side*.78,.053,1.62,.073,.104,linen);
      rect(0,side*.253,.05,1.59,.022,.042,linen);
    }
    rect(0,0,.055,.063,1.56,.08,linen);
    rect(0,-.817,.086,1.765,.037,.17,linen);
    rect(0,-1.202,.05,1.36,.491,.071,'#c9c5b9');
    for(let i=-12;i<=12;i++) rect(i*.054,-1.202,.091,.042,.47,.05,'#f3efe2');
  }
  windowBay(2.03,true);
  windowBay(-.92,false);
}
