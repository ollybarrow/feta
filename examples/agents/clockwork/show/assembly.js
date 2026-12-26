import * as T from 'three';

const el = id=>document.getElementById(id);
const clamp = value=>T.MathUtils.clamp(value,0,1);

function paper() {
  const sheet=document.createElement('canvas');
  sheet.width=sheet.height=768;
  const ctx=sheet.getContext('2d');
  const tint=ctx.createRadialGradient(385,296,55,385,340,550);
  tint.addColorStop(0,'#fffdf7');
  tint.addColorStop(1,'#dce5e1');
  ctx.fillStyle=tint;
  ctx.fillRect(0,0,768,768);
  ctx.fillStyle='#3e6c6b22';
  for (let y=12;y<768;y+=24) for (let x=12;x<768;x+=24) {
    ctx.beginPath(); ctx.arc(x,y,.9,0,2*Math.PI); ctx.fill();
  }
  const map=new T.CanvasTexture(sheet);
  map.colorSpace=T.SRGBColorSpace;
  return map;
}

export function assembly(asset,scene,toy,layout) {
  const steps=JSON.parse(el('steps').textContent);
  const sky=scene.background, plan=paper();
  const room=scene.children.filter(o=>!o.isLight && o!==toy);
  const shade=toy.children.filter(o=>o!==asset.scene);
  const lookup=new Map();
  steps.forEach((step,index)=>{
    step.seconds ||= Math.max(4,step.text.split(/\s+/).length*.34+1.3);
    step.parts.forEach((p,i)=>{
      if (lookup.has(p.name)) throw Error('Duplicate assembly part '+p.name);
      lookup.set(p.name,{...p,index,delay:i/Math.max(1,step.parts.length-1)});
    });
  });

  // The engine may put the actual mesh under a pivot node. Recover the
  // unsanitised glTF name and convert approach vectors to parent coordinates.
  scene.updateMatrixWorld(true);
  const parts=[],missing=new Set(lookup.keys());
  asset.scene.traverse(mesh=>{
    if (!mesh.isMesh) return;
    let part;
    for (let o=mesh;o && !part;o=o.parent) {
      const id=asset.parser.associations.get(o)?.nodes;
      part=lookup.get(asset.parser.json.nodes[id]?.name);
    }
    if (!part) throw Error('Missing assembly step for '+mesh.name);
    missing.delete(part.name);
    const basis=new T.Matrix3().setFromMatrix4(mesh.parent.matrixWorld).invert();
    const delta=new T.Vector3(...part.offset).applyMatrix3(basis);
    mesh.material=mesh.material.clone();
    parts.push({...part,mesh,delta,rest:mesh.position.clone(),ink:mesh.material.color.clone()});
  });
  if (missing.size) throw Error('Missing meshes '+[...missing].join(', '));

  let index=0, time=0, finished=false;
  function show(building,inside) {
    scene.background=building ? plan : sky;
    for (const o of room) o.visible=!building;
    for (const o of shade) o.visible=!building && !inside;
    for (const {mesh,hide,rest,name,ink} of parts) {
      const faint=!building && inside && hide;
      mesh.visible=true;
      mesh.position.copy(rest);
      mesh.castShadow=!faint;
      const mat=mesh.material;
      mat.color.copy(ink);
      mat.transparent=!!faint;
      mat.depthWrite=!faint;
      mat.opacity=faint ? (/ (leg|boot)$/.test(name) ? .38 : .075) : 1;
      mat.needsUpdate=true;
    }
    for (const id of ['previous','next','step']) el(id).hidden=!building;
    el('inside').hidden=building;
    el('inside').setAttribute('aria-pressed',String(inside));
    el('inside').querySelector('span').textContent=inside?'Show all':'See inside';
    el('simulate').setAttribute('aria-pressed',String(!building));
    el('assemble').setAttribute('aria-pressed',String(building));
    document.body.classList.toggle('build',building);
    layout();
  }
  const mute=new T.Color('#aabec8');
  // Move in to see the crank pins, then follow the stem up to the hinges.
  function framing(i) {
    if (i<5) return [74,203];
    if (i===5) return [93,240];
    if (i<8) return [122,306];
    if (i<11) return [150,183];
    if (i<14) return [111,310];
    return [135,370];
  }
  function focus() {
    const from=framing(Math.max(0,index-1));
    const t=T.MathUtils.smoothstep(time,0,1.28);
    return framing(index).map((v,i)=>T.MathUtils.lerp(from[i],v,t));
  }
  function draw() {
    const progress=time/steps[index].seconds;
    el('progress').style.transform='scaleX('+((index+progress)/steps.length)+')';
    for (const {mesh,rest,delta,index:at,delay,ink} of parts) {
      mesh.visible=at<=index;
      if (at>index) continue;
      mesh.material.color.copy(ink);
      if (at<index && index<steps.length-1) mesh.material.color.lerp(mute,.68);
      const t=at<index ? 1 : clamp((time-.48*delay)/1.55);
      const travel=1-t*t*(3-2*t);
      mesh.position.copy(rest).addScaledVector(delta,travel);
    }
  }
  function select(i,settled=false) {
    index=T.MathUtils.clamp(i,0,steps.length-1);
    const step=steps[index];
    time=settled?step.seconds:0;
    finished=false;
    el('title').textContent=step.title;
    el('instruction').textContent=step.text;
    el('count').textContent=(index+1)+' / '+steps.length;
    el('previous').disabled=index===0;
    el('next').disabled=index===steps.length-1;
    layout();
  }
  function advance(dt) {
    time+=dt;
    if (time<steps[index].seconds) return true;
    if (index<steps.length-1) select(index+1);
    else { time=steps[index].seconds; finished=true; }
    return !finished;
  }
  return {
    show,draw,advance,focus,
    start:settled=>select(0,settled),
    step:n=>select(index+n,true),
    resume() {
      if (finished) select(0);
      else if (time===steps[index].seconds) time=0;
    },
    get ended() { return finished; }
  };
}
