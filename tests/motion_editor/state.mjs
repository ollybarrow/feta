import assert from 'node:assert/strict';
import {readFileSync} from 'node:fs';
import test from 'node:test';
import {runInNewContext} from 'node:vm';

const files=['kinematics','state','viewport'];
const source=files.map(f=>readFileSync(new URL('../../src/motion_cli/editor/'+f+'.js',import.meta.url),'utf8'));
const {createMotion,surfacePoint}=runInNewContext(source.join('\n')+'\n({createMotion,surfacePoint})',
  {Blob,structuredClone});
const scene={half:[1,2,3],parts:[{name:'A*',center:[1,0,0]},{name:'B',center:[0,0,0]}]};
const initial={name:'Test',duration:2,fps:10,joints:[]};

test('author a rig from scratch and export literal names with independent nested keys',() => {
  const m=createMotion(scene,initial);
  m.add('hinge');
  assert.deepEqual([...m.joint.pivot],[1,0,0]);
  assert.equal(m.state.time,1);
  m.key(45);
  m.select('B');
  m.add('slider');
  m.edit(j => j.parent='hinge 1');
  m.choose('hinge 1');
  m.rename('Swing');
  const plan=JSON.parse(JSON.stringify(m.state.plan));
  assert.equal(plan.joints[0].parts[0],'part:A*');
  assert.equal(plan.joints[1].parent,'Swing');
  assert.equal(plan.joints[0].keys[1][1],45);
  assert.throws(()=>m.remove(),/dependents/);
  assert.throws(()=>m.edit(j=>j.parent='slider 1'),/cycle/);
  assert.throws(()=>m.edit(j=>j.parts.push('part:B')),/assigned/);
  assert.throws(()=>m.rename('$unresolved'),/name/);
  assert.equal(initial.joints.length,0);
  assert.equal(createMotion(scene,plan).state.rig.pose(1).get('Swing').value,45);
});

test('a key drag is a single undo step and a bad time never replaces a valid key',() => {
  const m=createMotion(scene,initial);
  m.add('slider');
  const token={};
  for (const t of [1.2,1.4,1.615]) m.move(1,t,token);
  assert.equal(m.undo,2);
  assert.throws(()=>m.move(1,2,token),/increasing/);
  assert.equal(m.joint.keys[1][0],1.615);
  m.restore(true);
  assert.equal(m.state.time,1);
  m.restore(false);
  assert.equal(m.state.time,1.615);
  m.stretch(4);
  assert.equal(m.state.time,3.23);
  assert.equal(m.joint.keys[1][0],3.23);
  m.seek(.4);
  m.key(.004);
  assert.equal(m.joint.keys.length,4);
  assert.deepEqual([...m.joint.keys[1]],[.4,.004]);
});

test('preserve checks, limits and undo when loading or editing invalid data',() => {
  const joint={id:'Motor',kind:'slider',axis:[1,0,0],parts:['part:B'],keys:[[0,0]],limits:[0,1]};
  const checks=[{kind:'travel',joint:'Motor',min:.01}];
  const plan={...initial,joints:[joint],checks};
  const m=createMotion(scene,plan);
  assert.throws(()=>m.rename('Slide'),/check/);
  assert.throws(()=>m.remove(),/check/);
  assert.throws(()=>m.key(2),/limits/);
  assert.throws(()=>m.load({...plan,checks:[]}),/checks/);
  assert.throws(()=>m.load({...plan,repairs:[]}),/editor/);
  assert.throws(()=>m.load({...plan,joints:[{...joint,parts:['part:missing']}]}),/Unknown/);
  assert.equal(m.undo,0);
  m.seek(1);
  m.key(.2);
  assert.deepEqual(structuredClone(m.state.plan.checks),checks);
});

test('a surface pivot uses the front face and maps the picked point back to rest space',() => {
  const vertices=new Float32Array([0,1].flatMap(z=>[[0,0,z],[1,0,z],[0,1,z]].flatMap(p=>[...p,0,0,0,0,0])));
  const geometry={vertices,indices:[0,1,2,3,4,5],pose:()=>[0,1,0,-1,0,0,0,0,1,1,0,2]};
  const view={focus:[0,0,0],right:[1,0,0],up:[0,1,0],toward:[0,0,1],width:2};
  const hit=surfacePoint(geometry,{start:0,count:6},null,view,2,{x:.875,y:.25});
  assert.deepEqual([...hit],[.25,.25,1]);
});
