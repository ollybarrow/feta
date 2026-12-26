import * as T from 'three';
import {GLTFLoader} from 'three/addons/loaders/GLTFLoader.js';
import {room} from '../../pegasus/show/room.js';
import {controls} from './input.js';
import {assembly} from './assembly.js';

const el=id=>document.getElementById(id);
const canvas=document.querySelector('canvas');
const period=4*Math.PI*40;
const reduced=matchMedia('(prefers-reduced-motion: reduce)').matches;

async function simulate() {
  const renderer=new T.WebGLRenderer({canvas,antialias:true});
  const gl=renderer.getContext();
  const info=gl.getExtension('WEBGL_debug_renderer_info');
  const software=!!info && /swiftshader|llvmpipe|software/i.test(gl.getParameter(info.UNMASKED_RENDERER_WEBGL));
  const scene=new T.Scene(), toy=new T.Group();
  const camera=new T.PerspectiveCamera(31,1,1,5000);
  const bytes=Uint8Array.from(atob(el('model').textContent),c=>c.charCodeAt(0));
  const asset=await new GLTFLoader().parseAsync(bytes.buffer,'');
  const model=asset.scene;
  model.scale.setScalar(1000);
  model.traverse(o=>{
    if (!o.isMesh) return;
    o.castShadow=true;
    o.receiveShadow=!software;
    o.material.roughness=.55;
    o.material.side=T.FrontSide;
    if (software) o.material=new T.MeshLambertMaterial({color:o.material.color});
  });
  toy.add(model);
  scene.add(toy);
  const scroll=room(scene,toy,renderer,software,120,32);
  const clip=asset.animations[0], mixer=new T.AnimationMixer(model);
  mixer.clipAction(clip).play();
  mixer.setTime(0);

  let building=false, inside=false, playing=false, welcome=false, dirty=true;
  let distance=0, lead=0, velocity=0, last=0, intro=0, scale=1, dragStart=0, span;
  const guide=assembly(asset,scene,toy,layout);
  const input=controls(canvas,camera,model,{
    building:()=>building, scale:()=>scale, redraw:()=>{dirty=true;},
    center:()=>{lead=0;}, push, toggle, move,
    hold(){welcome=false; dragStart=lead; run(false);},
    coast(speed){velocity=speed;}
  });

  function layout() {
    const top=54;
    const bottom=building ? innerHeight-el('step').getBoundingClientRect().top+12 : 77;
    const available=Math.max(innerHeight*.48,innerHeight-top-bottom);
    camera.setViewOffset(innerWidth,innerHeight,0,(bottom-top)/2,innerWidth,innerHeight);
    span=Math.max((building?370:325)*innerHeight/available,(building?470:420)/camera.aspect);
    dirty=true;
  }
  function resize() {
    const cap=software?300000:3500000;
    renderer.setPixelRatio(Math.min(devicePixelRatio,2,Math.sqrt(cap/(innerWidth*innerHeight))));
    renderer.setSize(innerWidth,innerHeight,false);
    layout();
  }
  function render() {
    const {yaw,pitch,zoom}=input.view;
    const [targetY,range]=building ? guide.focus() : [135,325];
    const h=span*(building?range/370:1)/zoom;
    const r=h/2/Math.tan(camera.fov*Math.PI/360);
    scene.fog.density=.00044*Math.min(1,680/r);
    scale=h/innerHeight;
    camera.position.set(r*Math.sin(yaw)*Math.cos(pitch),targetY+r*Math.sin(pitch),r*Math.cos(yaw)*Math.cos(pitch));
    camera.lookAt(0,targetY,0);
    toy.position.x=-58+lead;
    mixer.setTime(building?0:clip.duration*T.MathUtils.euclideanModulo(distance,period)/period);
    if (building) guide.draw();
    else scroll(distance-lead+58);
    renderer.render(scene,camera);
    const hint=el('hint');
    hint.hidden=building || inside || !welcome || intro<1 || playing || input.busy;
    if (!hint.hidden) {
      const p=new T.Vector3(toy.position.x-53,114,8).project(camera);
      hint.style.left=T.MathUtils.clamp((p.x+1)*innerWidth/2,65,innerWidth-65)+'px';
      hint.style.top=((1-p.y)*innerHeight/2-34)+'px';
    }
    dirty=false;
  }

  function run(on) {
    playing=on;
    const label=building && guide.ended ? 'Replay' : on?'Pause':'Play';
    el('play').querySelector('span').textContent=label;
    el('glyph').setAttribute('d',on?'M9 5v14m6-14v14':'M7 5l11 7-11 7z');
    velocity=0;
    dirty=true;
  }
  function limit() {
    return Math.min(38,scale*innerWidth*(innerWidth<600?.065:.1));
  }
  function push(mm,net) {
    distance+=mm;
    lead=T.MathUtils.clamp(net===undefined?lead+mm:dragStart+net,-limit(),limit());
    dirty=true;
  }
  function move(direction) {
    if (building) guide.step(direction);
    else {welcome=false; push(direction*18);}
    run(false);
  }
  function toggle() {
    welcome=false;
    if (building && !playing) guide.resume();
    run(!playing);
  }
  function restart(auto=true) {
    distance=0; lead=0; intro=auto?0:1; welcome=!building && !inside;
    if (building) guide.start(!auto);
    run(auto);
  }
  function mode() {
    building=location.hash==='#build';
    inside=location.hash==='#drive';
    input.reset();
    guide.show(building,inside);
    restart(!reduced);
  }
  el('simulate').onclick=()=>{if (building) location.hash='simulate';};
  el('assemble').onclick=()=>{if (!building) location.hash='build';};
  el('inside').onclick=()=>{
    inside=!inside;
    guide.show(false,inside);
  };
  el('play').onclick=toggle;
  el('restart').onclick=()=>restart();
  el('previous').onclick=()=>move(-1);
  el('next').onclick=()=>move(1);
  window.onhashchange=mode;
  window.onresize=resize;

  function frame(t) {
    const dt=Math.min(.25,(t-last)/1000); last=t;
    if (playing) {
      if (building) {
        if (!guide.advance(dt)) run(false);
      } else if (welcome) {
        intro=Math.min(1,intro+dt/3.6);
        distance=period*(intro-Math.sin(intro*Math.PI*2)/(Math.PI*2));
        lead=-limit()*Math.cos(intro*Math.PI);
        if (intro===1) run(false);
      } else push(219*dt);
      dirty=true;
    } else if (!building && !input.held && Math.abs(velocity)>.5) {
      const decay=Math.exp(-3.4*dt);
      push(velocity*(1-decay)/3.4);
      velocity*=decay;
    }
    if (!input.held && !(playing && welcome) && Math.abs(lead)>.03) {
      lead*=Math.exp(-3.1*dt); dirty=true;
    }
    input.tick(dt);
    if (dirty) render();
    requestAnimationFrame(frame);
  }
  resize();
  mode();
  render();
  el('fallback').hidden=true;
  requestAnimationFrame(frame);
}

simulate().catch(err=>{
  console.error(err);
  el('fallback').textContent='Could not open Pippin. Use a WebGL 2 browser with graphics enabled.';
});
