// Compare the offline joint preview to native playback of a generated Packed GLB.
// Run with node --test tests/motion_editor/parity.mjs after building Feta.
import assert from 'node:assert/strict';
import {execFileSync} from 'node:child_process';
import {existsSync, mkdtempSync, readFileSync, rmSync, writeFileSync} from 'node:fs';
import {tmpdir} from 'node:os';
import {join, resolve} from 'node:path';
import test from 'node:test';
import {fileURLToPath} from 'node:url';
import {runInNewContext} from 'node:vm';

const root = fileURLToPath(new URL('../../',import.meta.url));
const binary = process.env.FETA_BIN ? resolve(process.env.FETA_BIN) : join(root,'target/debug/feta');
const skip = !process.env.FETA_BIN && !existsSync(binary) && 'Build Feta or set FETA_BIN first.';

function project(html) {
  const data = html.match(/<script id="project" type="application\/json">([^<]+)<\/script>/);
  assert.ok(data,'Missing embedded project');
  return JSON.parse(data[1]);
}

const scene = {
  version:1, name:'Pivoting carriage',
  parts:['Arm','Slide','Rotor A'].map((name,i) => ({
    name, shape:{type:'box',size:[0.12,0.1,0.15],center:[i*0.3,0.1,-0.2]}
  }))
};

// Frame zero must be the rest pose because Director emits relative transforms.
// Declare children first and put a hinge key between the regular sample times.
const plan = {
  name:'Fold',duration:1,fps:4,
  joints:[
    {id:'spin',kind:'hinge',parent:'travel',parts:['Rotor*'],axis:[-2,3,1],
     pivot:[0.55,0.1,-0.3],drive:{joint:'bend',ratio:-0.75}},
    {id:'travel',kind:'slider',parent:'bend',parts:['Slide'],axis:[1,2,-1],
     ease:'smooth',keys:[[0,0],[1,0.4]]},
    {id:'bend',kind:'hinge',parts:['Arm'],axis:[2,-1,4],pivot:[0.1,0.2,0],
     ease:'smooth',keys:[[0,0],[0.375,80],[1,-20]]}
  ]
};

test('nested hinge, slider and drive agree with Packed GLB poses between samples', {skip}, t => {
  const dir = mkdtempSync(join(tmpdir(),'feta-rig-'));
  t.after(() => rmSync(dir,{recursive:true,force:true}));
  const run = (...args) => execFileSync(binary,args,{
    cwd:dir,env:{...process.env,FETA_UPDATE_CHECK:'0'}
  });
  writeFileSync(join(dir,'scene.json'),JSON.stringify(scene));
  writeFileSync(join(dir,'plan.json'),JSON.stringify(plan));
  run('animate','scene.json','plan.json','--editor','editor.html');
  const html = readFileSync(join(dir,'editor.html'),'utf8');
  const source = readFileSync(join(root,'src/motion_cli/editor/kinematics.js'),'utf8');
  assert.ok(html.includes(source),'Rebuild Feta to embed current kinematics.js');
  const compileRig = runInNewContext(source+'\ncompileRig');
  const draft = project(html).plan;
  const rig = compileRig(draft);
  assert.deepEqual([...rig.times],[0,0.25,0.375,0.5,0.75,1]);
  // Halfway to the first sample, interpolate baked values, not the smooth curve.
  assert.ok(Math.abs(rig.pose(0.125).get('travel').value-0.03125) < 1e-9);

  writeFileSync(join(dir,'expanded.json'),JSON.stringify(draft));
  run('animate','scene.json','expanded.json','-o','clip');
  run('video','clip/model.glb','--play','--fps','16','--seconds','1','--director','play.html');
  const {parts,motion} = project(readFileSync(join(dir,'play.html'),'utf8')).scene;
  assert.equal(motion.frames,17);
  assert.equal(motion.fps,16);
  for (const joint of plan.joints) {
    const name = joint.id === 'spin' ? 'Rotor A' : joint.parts[0];
    const part = parts.findIndex(p => p.name === name);
    assert.ok(part >= 0 && motion.tracks[part],'Missing native track for '+name);
    const bytes = Buffer.from(motion.tracks[part],'base64');
    assert.equal(bytes.length,48*motion.frames);
    for (let frame=0; frame<motion.frames; frame++) {
      const time = frame/motion.fps;
      const {matrix} = rig.pose(time).get(joint.id);
      assert.equal(matrix.length,12);
      for (let i=0;i<12;i++) {
        const native = bytes.readFloatLE(frame*48+4*i);
        assert.ok(Math.abs(matrix[i]-native) < 2e-6,
          joint.id+' at '+time+' s, coefficient '+i+': '+matrix[i]+' vs '+native);
      }
    }
  }
});
