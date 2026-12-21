import assert from 'node:assert/strict';
import {readFileSync} from 'node:fs';
import test from 'node:test';
import {runInNewContext} from 'node:vm';

const code = readFileSync(new URL('../../src/motion_cli/editor/kinematics.js',import.meta.url),'utf8');
const compile = runInNewContext(code+'\ncompileRig');
const arm = {id:'arm',kind:'hinge',axis:[0,0,4],pivot:[1,0,0],keys:[[0,0],[1,90]]};
const ram = {id:'ram',kind:'slider',axis:[2,0,0],keys:[[0,0],[1,2]]};
const rig = (...joints) => compile({fps:4,duration:1,joints});
const point = (m,[x,y,z]) => [0,1,2].map(i => x*m[i]+y*m[3+i]+z*m[6+i]+m[9+i]);
const near = (a,b) => assert.ok(Math.abs(a-b)<1e-6, a+' ≠ '+b);
const nearPoint = (a,b) => a.forEach((v,i) => near(v,b[i]));

test('an unrigged model holds still and single-key clips hold through both endpoints',() => {
  assert.equal(rig().pose(0).size,0);
  const frozen = rig({...ram,keys:[[.5,3]],limits:[3,3]});
  for (const t of [-1,0,.5,1,2]) {
    const {matrix,value} = frozen.pose(t).get('ram');
    assert.equal(value,3);
    assert.equal(matrix.constructor.name,'Float32Array');
    assert.equal(matrix.length,12);
    nearPoint(point(matrix,[1,2,3]),[4,2,3]);
  }
  assert.throws(() => frozen.pose(NaN),/time/);
});

test('nested joint axes and pivots travel in their parent frame, independent of list order',() => {
  const slider = {...ram,parent:'arm'};
  const {pose} = rig(slider,arm);
  const m = pose(1).get('ram').matrix;
  nearPoint(point(m,[0,0,0]),[1,1,0]);
  nearPoint(point(m,[0,1,1]),[0,1,1]);
  const swivel = {...arm,id:'swivel',parent:'ram',axis:[1,0,0],pivot:[1,1,0]};
  const tip = rig(swivel,slider,arm).pose(1).get('swivel').matrix;
  nearPoint(point(tip,[1,2,0]),[0,2,1]);
});

test('a drive reads scalar values, without inheriting the source transform',() => {
  const coupled = {...ram,keys:[],drive:{joint:'arm',ratio:-.01,offset:.2}};
  const {pose} = rig(coupled,arm);
  nearPoint(point(pose(.25).get('ram').matrix,[0,1,0]),[-.025,1,0]);
  near(pose(1).get('ram').value,-.7);
  assert.throws(() => rig({...coupled,limits:[0,1]},arm),/limits/);
  assert.throws(() => rig({...coupled,ease:'smooth'},arm),/drive/);
  assert.throws(() => rig({...coupled,drive:{joint:'arm',ratio:Infinity}},arm),/drive/);
});

test('smooth keys bake on the shared timeline, followed by linear GLB interpolation',() => {
  const smooth = {...ram,ease:'smooth'};
  const plain = rig(smooth);
  near(plain.pose(.25).get('ram').value,.3125);
  near(plain.pose(.125).get('ram').value,.15625);
  const extra = rig(smooth,{...arm,keys:[[.125,70]]});
  assert.deepEqual([...extra.times],[0,.125,.25,.5,.75,1]);
  near(extra.pose(.125).get('ram').value,.0859375);
  near(extra.pose(.1875).get('ram').value,(.0859375+.3125)/2);
});

test('authored times win over frame coincidences, while colliding keys fail',() => {
  const marked = {...ram,keys:[[.33333334,2]]};
  const clip = compile({fps:3,duration:1,joints:[marked]});
  assert.deepEqual([...clip.times],[0,.33333334,2/3,1]);
  assert.throws(() => rig(marked,{...arm,keys:[[1/3,0]]}),/glTF precision/);
  assert.throws(() => rig({...arm,keys:[[.999999999,0]]}),/glTF precision/);
  assert.throws(() => rig({...ram,limits:[0,1],keys:[[0,0],[.023,1.2],[.025,0]]}),/limits/);
});

test('unwrapped full turns are sampled along the short arc without losing direction',() => {
  const spin = {...arm,pivot:[0,0,0],keys:[[0,0],[1,-360]]};
  const {pose} = rig(spin);
  nearPoint(point(pose(.125).get('arm').matrix,[1,0,0]),[Math.SQRT1_2,-Math.SQRT1_2,0]);
  near(pose(.875).get('arm').value,-315);
  assert.throws(() => rig({...spin,keys:[[0,0],[.25,179.999]]}),/180/);
  assert.throws(() => rig({...spin,keys:[[0,0],[1,720]]}),/180/);
});

test('invalid geometry, keys and cyclic parent or drive dependencies fail during compilation',() => {
  for (const edit of [
    {axis:[0,0,0]}, {axis:[0,1]}, {axis:[1,0,NaN]}, {pivot:null}, {pivot:[0,-2e9,0]},
    {limits:[1,0]}, {kind:'link'}, {keys:[[0,1],[0,2]]}, {keys:[[1.1,0]]}, {keys:[[-1,0]]},
    {keys:[[0,'2']]}, {keys:[[0,1e10]]}, {keys:[]}, {ease:'elastic'}, {parent:'missing'}
  ]) assert.throws(() => rig({...arm,...edit}));
  assert.throws(() => rig(arm,arm),/Duplicate/);
  assert.throws(() => rig({...arm,parent:'ram'},{...ram,keys:[],drive:{joint:'arm',ratio:1}}),/cycle/);
});

test('clip and global sample budgets apply before posing',() => {
  const plan = {fps:120,duration:120,joints:[arm]};
  for (const edit of [{fps:121},{fps:3.5},{duration:0},{duration:121},{duration:NaN}])
    assert.throws(() => compile({...plan,...edit}));
  const joints = Array.from({length:14},(_,i) => ({...ram,id:'slide'+i}));
  assert.throws(() => compile({...plan,joints}),/budget/);
  const keys = Array.from({length:16001},(_,i) => [i/16000,0]);
  assert.throws(() => rig({...ram,keys}),/16,000/);
});
