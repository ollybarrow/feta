import * as T from 'three';

function painting(w, h, draw) {
  const canvas = document.createElement('canvas');
  canvas.width = w; canvas.height = h;
  const ctx = canvas.getContext('2d');
  draw(ctx, w, h);
  const map = new T.CanvasTexture(canvas);
  map.colorSpace = T.SRGBColorSpace;
  map.wrapS = map.wrapT = T.RepeatWrapping;
  map.anisotropy = 1;
  return map;
}

function grain(ctx, w, h, amount) {
  let seed = 4712;
  const pixels = ctx.getImageData(0, 0, w, h);
  for (let i=0; i<pixels.data.length; i+=4) {
    seed = Math.imul(seed, 1664525) + 1013904223 | 0;
    const n = amount * seed / 2147483648;
    for (let j=0; j<3; ++j) pixels.data[i+j] += n;
  }
  ctx.putImageData(pixels, 0, 0);
}

function rug(ctx, w, h) {
  ctx.fillStyle = '#79b6c0';
  ctx.fillRect(0, 0, w, h);
  for (const y of [0,h]) {
    ctx.fillStyle = '#548f99';
    ctx.fillRect(0,y-12,w,24);
    for (let i=0;i<w;i+=6) ctx.fillRect(i,y-21,3,42);
    ctx.fillStyle = '#fff0cc';
    ctx.fillRect(0,y-48,w,96);
    ctx.fillStyle = '#79b6c0';
    ctx.fillRect(0,y-42,w,84);
    ctx.fillStyle = '#fff4e0';
    ctx.fillRect(0,y-26,w,52);
    for (let i=0;i<w;i+=64) {
      ctx.beginPath();
      const d=y===0?1:-1;
      ctx.moveTo(i+20,y+80*d); ctx.lineTo(i+32,y+69*d);
      ctx.lineTo(i+44,y+80*d); ctx.lineTo(i+32,y+91*d);
      ctx.fill();
    }
  }
  ctx.fillStyle = '#fff6dba6';
  for (const y of [159,h-159]) for (let x=128; x<w; x+=256) {
    ctx.beginPath();
    for (let i=0; i<8; ++i) {
      const r=i%2===0?17:5, a=i*Math.PI/4;
      ctx.lineTo(x+r*Math.cos(a),y+r*Math.sin(a));
    }
    ctx.fill();
    for (const dx of [-33,33]) {
      ctx.beginPath();
      ctx.arc(x+dx,y,3.4,0,2*Math.PI);
      ctx.fill();
    }
  }
  ctx.fillStyle = '#ffffff15';
  for (let i=0;i<h;i+=3) ctx.fillRect(0,i,w,1);
  for (let i=0;i<w;i+=3) ctx.fillRect(i,0,1,h);
  grain(ctx,w,h,21);
}

function parquet(ctx,w,h) {
  const colors = ['#e4b982','#eabc86','#dfb07b','#edbf8e','#e4b17b','#eabd8a','#e5b57f','#f4c78f'];
  for (let i=0;i<8;++i) {
    ctx.fillStyle = colors[i];
    const y = i*h/8;
    ctx.fillRect(0,y,w,h/8);
    ctx.fillStyle = '#89603966';
    ctx.fillRect(0,y,w,2);
    ctx.fillRect(i*327%w,y,2,h/8);
    for (let j=0;j<64;++j) {
      ctx.beginPath();
      ctx.strokeStyle = j%2 ? '#ffe4b432' : '#98643619';
      ctx.lineWidth = 1+(j%5)*.34;
      for (let x=0;x<=w;x+=8) ctx.lineTo(x,y+2*j+Math.sin(x*.012272+7*i)*Math.sin(j*.15)*6);
      ctx.stroke();
    }
  }
  grain(ctx,w,h,5);
}

export function room(scene, toy, renderer, software, wheelbase=125, trackHalf=12) {
  scene.background = new T.Color('#f5e8d3');
  scene.fog = new T.FogExp2('#f5e8d3', .00044);
  scene.add(new T.HemisphereLight(0xfffaf5,0xf1d3c3,1.56));
  const key = new T.DirectionalLight(0xfff2e8,2.14);
  key.position.set(-205,460,265);
  key.castShadow = true;
  const sun = key.shadow;
  sun.mapSize.setScalar(software ? 512 : 1024);
  Object.assign(sun.camera,{left:-340,right:340,top:340,bottom:-340,near:10,far:1200});
  sun.camera.updateProjectionMatrix();
  sun.normalBias = .44; sun.bias = -.00018;
  sun.radius = 3;
  scene.add(key);
  const edge = new T.DirectionalLight(0xfff8ef,1.55);
  edge.position.set(210,240,-250);
  scene.add(edge);
  renderer.shadowMap.enabled = true;
  renderer.shadowMap.type = software ? T.BasicShadowMap : T.PCFSoftShadowMap;
  const Finish = software ? T.MeshLambertMaterial : T.MeshStandardMaterial;

  function plane(root, w,h, x,y,z,mat) {
    const mesh = new T.Mesh(new T.PlaneGeometry(w,h),mat);
    mesh.rotation.x = -Math.PI/2;
    mesh.position.set(x,y,z);
    mesh.receiveShadow = true;
    root.add(mesh);
    return mesh;
  }
  const floor = painting(1024,1024,parquet), mat = painting(1024,1024,rug);
  floor.repeat.set(10,10); mat.repeat.set(20,1);
  plane(scene,9600,9600,0,-3,0,new Finish({map:floor}));
  plane(scene,9600,480,0,0,0,new Finish({map:mat}));
  const wall = painting(4,256,(ctx,w,h)=>{
    const wash = ctx.createLinearGradient(0,0,0,h);
    wash.addColorStop(0,'#fff9ed');
    wash.addColorStop(.93,'#e5d6bd');
    wash.addColorStop(.94,'#faf3df');
    wash.addColorStop(.995,'#efdfca');
    wash.addColorStop(1,'#b99d82');
    ctx.fillStyle=wash;
    ctx.fillRect(0,0,w,h);
  });
  const back = plane(scene,9600,860,0,427,-710,new T.MeshBasicMaterial({map:wall}));
  back.rotation.x=0;
  const shade = painting(128,128,ctx=>{
    const spot=ctx.createRadialGradient(64,64,0,64,64,62);
    spot.addColorStop(0,'#240d0aee'); spot.addColorStop(.4,'#33191691'); spot.addColorStop(1,'#241b1700');
    ctx.fillStyle=spot; ctx.fillRect(0,0,128,128);
  });
  function contact(root,x,z,w,h,opacity,y=.16) {
    const mat=new T.MeshBasicMaterial({map:shade,transparent:true,depthWrite:false,opacity});
    plane(root,w,h,x,y,z,mat).receiveShadow=false;
  }
  contact(toy,64,0,342,140,.33);
  for (const x of [0,wheelbase]) for (const side of [1,-1]) contact(toy,x,side*trackHalf,79,45,.77);

  // Repeat the nursery along the track, keeping world coordinates small.
  const playroom = new T.Group();
  scene.add(playroom);
  for (let i=-2;i<=2;i++) {
    const offset = i*1260;
    function block(x,y,z,size,paint,rot=0) {
      const geo = size instanceof Array ? new T.BoxGeometry(...size) : new T.SphereGeometry(size,32,24);
      const obj = new T.Mesh(geo,new Finish({color:paint}));
      obj.position.set(offset+x,y,z); obj.rotation.y=rot;
      playroom.add(obj);
      if (y < 50) contact(playroom,offset+x,z,178,152,.65,-2.6);
    }
    block(-505,29,-382,[64,64,64],'#da8655',.4);
    block(-428,29,-397,[64,64,64],'#e8b15b',.12);
    block(-473,93,-389,[64,64,64],'#5faaa3',-.19);
    block(213,32,-401,35,'#ee7860');
    block(565,23,-325,[52,52,52],'#9cbb97',-.32);
  }
  return d=>{
    floor.offset.x=d/960;
    mat.offset.x=d/480;
    playroom.position.x=-d+1260*Math.round(d/1260);
  };
}
