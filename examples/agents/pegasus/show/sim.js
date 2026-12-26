import * as T from 'three';
import { GLTFLoader } from 'three/addons/loaders/GLTFLoader.js';
import {room} from './room.js';

const el = id => document.getElementById(id);
const canvas = document.querySelector('canvas');
const period = 4*Math.PI*40; // Two turns of a wheel with 40 mm rolling radius.

async function simulate() {
  const renderer = new T.WebGLRenderer({canvas, antialias:true, alpha:false});
  const gl = renderer.getContext();
  const info = gl.getExtension('WEBGL_debug_renderer_info');
  const software = !!info && /swiftshader|llvmpipe|software/i.test(gl.getParameter(info.UNMASKED_RENDERER_WEBGL));
  const scene = new T.Scene();
  const camera = new T.PerspectiveCamera(31, 1, 1, 5000);
  const toy = new T.Group();
  const buffer = Uint8Array.from(atob(el('model').textContent), c=>c.charCodeAt(0));
  const asset = await new GLTFLoader().parseAsync(buffer.buffer,'');
  const model = asset.scene;
  model.scale.setScalar(1000);
  model.traverse(o=>{
    if (!o.isMesh) return;
    o.castShadow = o.receiveShadow = true;
    o.material.roughness=.57;
    o.material.side=T.FrontSide;
    if (software) {
      o.material = new T.MeshLambertMaterial({color:o.material.color});
      o.receiveShadow=false;
    }
  });
  toy.add(model);
  scene.add(toy);
  const scroll = room(scene,toy,renderer,software);
  const clip = asset.animations[0];
  const mixer = new T.AnimationMixer(model);
  mixer.clipAction(clip).play();
  const hint = el('hint');
  const home = {yaw:.56, pitch:.30, zoom:1};
  let view = {...home}, rotating=false, drive=false, welcome=true;
  let distance=0, lead=0, velocity=0, last=0, dirty=true, intro=0;
  const pointer = new T.Vector2(), ray = new T.Raycaster(), contacts=new Map();
  let drag=null, scale;

  function render() {
    const {yaw,pitch,zoom}=view;
    const h = Math.max(371, (innerWidth<600?400:446)/camera.aspect)/zoom;
    const r = h/2/Math.tan(camera.fov*Math.PI/360);
    // A narrow view backs the camera up. Keep the same atmospheric contrast.
    scene.fog.density=.00044*Math.min(1,680/r);
    scale=h/innerHeight;
    camera.position.set(r*Math.sin(yaw)*Math.cos(pitch),r*Math.sin(pitch),r*Math.cos(yaw)*Math.cos(pitch));
    camera.position.y+=112;
    camera.lookAt(0,112,0);
    toy.position.x=-58+lead;
    scroll(distance-lead+58);
    mixer.setTime(clip.duration*T.MathUtils.euclideanModulo(distance,period)/period);
    renderer.render(scene,camera);
    const p = new T.Vector3(toy.position.x-64,121,8).project(camera);
    hint.style.left=T.MathUtils.clamp((p.x+1)*innerWidth/2,65,innerWidth-65)+'px';
    hint.style.top=((1-p.y)*innerHeight/2-34)+'px';
    hint.hidden=!welcome || intro<1 || drive || rotating || drag!==null;
    dirty=false;
  }

  function resize() {
    const cap = software ? 300000 : 3500000;
    renderer.setPixelRatio(Math.min(devicePixelRatio,2,Math.sqrt(cap/(innerWidth*innerHeight))));
    renderer.setSize(innerWidth,innerHeight,false);
    camera.aspect=innerWidth/innerHeight;
    camera.updateProjectionMatrix();
    dirty=true;
  }
  function run(on) {
    drive=on;
    el('play').querySelector('span').textContent=on?'Pause':'Play';
    el('glyph').setAttribute('d',on?'M9 5v14m6-14v14':'M7 5l11 7-11 7z');
    velocity=0;
    dirty=true;
  }
  function orbit(on) {
    rotating=on;
    el('rotate').setAttribute('aria-pressed',String(on));
    el('reset').hidden=false;
    dirty=true;
  }
  function limit() {
    return Math.min(40,scale*innerWidth*(innerWidth<600?.065:.1));
  }
  function push(mm) {
    distance+=mm;
    const offset=drag?.roll ? drag.start+distance-drag.from : lead+mm;
    lead=T.MathUtils.clamp(offset,-limit(),limit());
    dirty=true;
  }
  function toggle() { welcome=false; run(!drive); }
  el('play').onclick=toggle;
  el('rotate').onclick=()=>orbit(!rotating);
  el('reset').onclick=()=>{ orbit(false); view={...home}; lead=0; el('reset').hidden=true; };
  el('restart').onclick=()=>{ distance=0; lead=0; intro=0; welcome=true; run(true); };
  function hit(e) {
    pointer.set(e.clientX/innerWidth*2-1,1-e.clientY/innerHeight*2);
    ray.setFromCamera(pointer,camera);
    return ray.intersectObject(toy,true).length>0;
  }
  function gap() {
    const [a,b]=contacts.values();
    return Math.hypot(a.clientX-b.clientX,a.clientY-b.clientY);
  }
  function zoom(factor) {
    view.zoom=T.MathUtils.clamp(view.zoom*factor,.65,3);
    orbit(false);
  }
  canvas.onwheel=e=>{ e.preventDefault(); zoom(Math.exp(-.001*e.deltaY)); };
  canvas.onpointerdown=e=>{
    canvas.setPointerCapture(e.pointerId);
    contacts.set(e.pointerId,e);
    const roll=contacts.size===1 && hit(e);
    drag={roll,since:e.timeStamp,travel:0,start:lead,from:distance};
    if (roll) { welcome=false; run(false); if (rotating) orbit(false); }
    else { velocity=0; orbit(false); }
  };
  canvas.onpointermove=e=>{
    if (!contacts.has(e.pointerId)) return;
    const pinch=contacts.size===2, prev=contacts.get(e.pointerId);
    const before=pinch?gap():0;
    contacts.set(e.pointerId,e);
    if (pinch) { if (before>0) zoom(gap()/before); return; }
    const dx=e.clientX-prev.clientX,dy=e.clientY-prev.clientY;
    if (!drag.roll) {
      view.yaw-=dx*.008;
      view.pitch=T.MathUtils.clamp(view.pitch+dy*.007,.03,1.44);
      dirty=true;
      return;
    }
    const mm=(dx*Math.cos(view.yaw)+dy*Math.sin(view.yaw)*Math.sin(view.pitch))*scale;
    drag.travel+=Math.abs(mm);
    velocity=T.MathUtils.clamp(mm*1000/Math.max(12,e.timeStamp-prev.timeStamp),-500,500);
    push(mm);
  };
  canvas.onpointerup=canvas.onpointercancel=e=>{
    const prev=contacts.get(e.pointerId);
    if (!prev || !contacts.delete(e.pointerId) || contacts.size) return;
    if (e.type==='pointercancel' || e.timeStamp-prev.timeStamp>100) velocity=0;
    if (drag.roll && drag.travel<2 && e.timeStamp-drag.since<350 && e.type==='pointerup') velocity=475;
    drag=null; dirty=true;
  };
  window.onkeydown=e=>{
    if (e.code==='Space' && e.target.tagName!=='BUTTON') { e.preventDefault(); toggle(); }
    if (['ArrowLeft','ArrowRight'].includes(e.key)) {
      e.preventDefault(); welcome=false; run(false); push(e.key==='ArrowLeft'?-18:18);
    }
  };
  function frame(t) {
    const dt=Math.min(.25,(t-last)/1000); last=t;
    if (drive) {
      if (welcome) {
        intro=Math.min(1,intro+dt/3.6);
        distance=period*(intro-Math.sin(intro*Math.PI*2)/(Math.PI*2));
        lead=-limit()*Math.cos(intro*Math.PI);
        if (intro===1) run(false);
      } else push(219*dt);
      dirty=true;
    } else if (!drag && Math.abs(velocity)>.5) {
      const decay=Math.exp(-3.4*dt);
      push(velocity*(1-decay)/3.4);
      velocity*=decay;
    }
    if (!drag && !(drive && welcome) && Math.abs(lead)>.03) { lead*=Math.exp(-3.1*dt); dirty=true; }
    if (rotating) { view.yaw+=dt*.57; dirty=true; }
    if (dirty) render();
    requestAnimationFrame(frame);
  }
  window.onresize=resize;
  resize();
  run(!matchMedia('(prefers-reduced-motion: reduce)').matches);
  if (!drive) intro=1;
  else lead=innerWidth<600?-26:-40;
  render();
  el('fallback').hidden=true;
  requestAnimationFrame(frame);
}

simulate().catch(err=>{
  console.error(err);
  el('fallback').textContent='Pippin needs WebGL 2. Open this file in a browser with graphics enabled.';
});
