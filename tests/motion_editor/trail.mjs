import assert from 'node:assert/strict';
import {readFileSync} from 'node:fs';
import test from 'node:test';
import {runInNewContext} from 'node:vm';

const source = ['kinematics','state','trail'].map(file =>
  readFileSync(new URL('../../src/motion_cli/editor/'+file+'.js',import.meta.url),'utf8')
).join('\n');
const scene = {parts:[{name:'Body',center:[0,0,0]},{name:'Mark',center:[1,0,0]}]};
const route = {name:'Carry',duration:1,fps:1,joints:[
  {id:'Long',kind:'slider',axis:[1,0,0],parts:[],keys:[[0,0],[.4,0],[1,1]]},
  {id:'Lift',parent:'Long',kind:'slider',axis:[0,1,0],parts:['part:Body','part:Mark'],
   keys:[[0,0],[.4,2],[1,2]]}
]};
function fixture(plan=route) {
  const paths={};
  const $ = id => ({setAttribute:(_,text) => paths[id]=text});
  const {createMotion,createTrail}=runInNewContext(source+'\n({createMotion,createTrail})',
    {Blob,structuredClone,$});
  const motion=createMotion(scene,plan);
  const {draw,pin}=createTrail(motion);
  const project=([x,y]) => [10*x,10*y];
  return {motion,paths,draw,project,pin};
}

test('virtual parent follows its first child part and includes off-frame corners',() => {
  const {motion,paths,draw,project}=fixture();
  assert.equal(motion.state.part,undefined);
  assert.equal(draw(project,'front').name,'Body');
  assert.equal(paths.trail,'M0.00,0.00L0.00,20.00L10.00,20.00');
  assert.equal(paths.trailKeys.match(/M/g).length,3);
  motion.select('Mark');
  assert.equal(draw(project,'front').name,'Mark');
  assert.equal(paths.trail,'M10.00,0.00L10.00,20.00L20.00,20.00');
});

test('scrubbing reuses the trace, orbit reprojects it, edits and undo rebuild it',() => {
  const {motion,paths,draw,project}=fixture();
  const rig=motion.state.rig, sample=rig.pose;
  let samples=0;
  rig.pose=t => { samples++; return sample(t); };
  draw(project,'front');
  assert.equal(samples,3);
  motion.seek(1);
  draw(()=>assert.fail('no projection while scrubbing'),'front');
  draw(([x,y])=>[10*y,-10*x],'rotated');
  assert.equal(samples,3);
  assert.equal(paths.trail,'M0.00,0.00L20.00,0.00L20.00,-10.00');
  motion.key(3);
  draw(project,'front');
  assert.ok(paths.trail.endsWith('L30.00,20.00'));
  motion.restore(true);
  draw(project,'front');
  assert.ok(paths.trail.endsWith('L10.00,20.00'));
});

test('hinge subframes trace an arc and a stationary centre clears the trail',() => {
  const {motion,paths,draw,project}=fixture({...route,joints:[
    {id:'Swing',kind:'hinge',axis:[0,0,1],pivot:[0,0,0],parts:['part:Mark','part:Body'],keys:[[0,0],[1,90]]}
  ]});
  draw(project,'front');
  assert.match(paths.trail,/L7.07,7.07L/);
  motion.select('Body');
  draw(project,'front');
  assert.equal(paths.trail,'');
  assert.equal(paths.trailKeys,'');
});

test('a long smoothed clip bounds pose work while keeping the authored peak',() => {
  const {paths,draw,project}=fixture({...route,duration:120,fps:120,joints:[
    {id:'Long',kind:'slider',axis:[1,0,0],parts:['part:Body'],ease:'smooth',
     keys:[[0,0],[.41234,1],[120,0]]}
  ]});
  draw(project,'front');
  const points=paths.trail.match(/[ML]/g).length;
  assert.ok(points>3 && points<=1024);
  assert.ok(paths.trail.includes('L10.00,0.00L'));
});

test('Fit covers the full guide on a small moving model and preserves the static framing',() => {
  const viewport = readFileSync(new URL('../../src/motion_cli/editor/viewport.js',import.meta.url),'utf8');
  const small = {center:[0,0,0],half:[.1,.1,.1]};
  small.parts = [{...small,name:'Body'}];
  const rest = new Float32Array([1,0,0,0,1,0,0,0,1,0,0,0]);
  function fit(joints) {
    const elements = {};
    const $ = id => elements[id] ??= {
      clientWidth:800,clientHeight:400,style:{},setAttribute(){},addEventListener(){}
    };
    let view;
    const {createMotion,makeViewport}=runInNewContext(
      source+'\n'+viewport+'\n({createMotion,makeViewport})',{
        Blob,structuredClone,$,devicePixelRatio:1,ResizeObserver:class {observe(){}},
        createGeometry:()=>({pose:(_,frame)=>frame.get('Long')?.matrix ?? rest}),
        createRenderer:()=>shot=>{view=shot.view;}
      });
    makeViewport(small,createMotion(small,{...route,joints}));
    const initial=view;
    $('overlays').onclick();
    $('fit').onclick();
    return [initial,view];
  }
  const [restView,hidden]=fit([]);
  assert.equal(restView.width,hidden.width);
  assert.ok(restView.width<1);
  const [guided,current]=fit([{...route.joints[0],parts:['part:Body'],keys:[[0,0],[1,10]]}]);
  assert.ok(guided.width>10);
  assert.ok(Math.abs(guided.focus[0]-5)<1e-6);
  assert.equal(current.width,restView.width);
});

test('surface traces follow an off-axis point through a slide and turn without changing the plan',()=>{
  const {motion,paths,draw,project,pin}=fixture({...route,joints:[
    {id:'Turn',kind:'hinge',parent:'Rail',axis:[0,0,1],pivot:[0,0,0],
     parts:['part:Body','part:Mark'],keys:[[0,0],[.5,90],[1,90]]},
    {id:'Rail',kind:'slider',axis:[1,0,0],parts:[],keys:[[0,0],[.5,0],[1,2]]}
  ]});
  const before=JSON.stringify(motion.state.plan);
  draw(project,'front');
  const original=paths.trail;
  pin([1,0,0]);
  draw(project,'front');
  assert.match(paths.trail,/^M10.00,0.00L/);
  assert.match(paths.trail,/L7.07,7.07L/);
  assert.match(paths.trail,/L20.00,10.00$/);
  pin();
  draw(project,'front');
  assert.equal(paths.trail,original);
  pin([0,1,0]);
  motion.select('Mark');
  draw(project,'front');
  assert.match(paths.trail,/^M10.00,0.00L/);
  assert.equal(JSON.stringify(motion.state.plan),before);
});
