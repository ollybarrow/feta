import assert from 'node:assert/strict';
import {readFileSync} from 'node:fs';
import test from 'node:test';
import {runInNewContext} from 'node:vm';

const source=['gap_triangle','gap_search','row_solver'].map(file=>readFileSync(new URL(
  '../../src/operations/disassembly/viewer/'+file+'.js',import.meta.url),'utf8')).join('\n');

function solver(performance) {
  return runInNewContext(source+'\n;({equalRow,rowRecipe})',{performance,setTimeout});
}
const {equalRow,rowRecipe}=solver(performance);
const active=()=>true;

// A quadrilateral in mm, stored like the picking mesh in local metres.
function part(name,vertices) {
  const values=[0,1,2].map(k=>vertices.map(p=>p[k]));
  const center=values.map(v=>(Math.min(...v)+Math.max(...v))/2000);
  const half=values.map(v=>(Math.max(...v)-Math.min(...v))/2000);
  const xyz=Float64Array.from(vertices.flatMap(p=>p.map((n,k)=>n/1000-center[k])));
  const indices=Uint32Array.of(0,3,6,0,6,9);
  return {name,center,half,geometry:{xyz,indices}};
}
function sheet(name,y,height=10,x=0) {
  return part(name,[[x,y,0],[x+10,y,0],[x+10,y+height,0],[x,y+height,0]]);
}
function slope(name,y,x=0,rise=10) {
  return part(name,[[x,y,0],[x+10,y+rise,0],[x+10,y+rise,3],[x,y,3]]);
}
function near(actual,expected) {
  assert.ok(Math.abs(actual-expected)<=.00011,`${actual} mm vs ${expected} mm`);
}
function verify(row,mm) {
  assert.equal(row.offsets[0],0);
  assert.equal(row.offsets.at(-1),0);
  assert.equal(row.hits.length,row.order.length-1);
  for(const hit of row.hits) {
    const [a,b]=hit.points;
    near(hit.mm,mm);
    near(Math.hypot(...a.map((v,k)=>v-b[k]))*1000,mm);
  }
}

test('unequal shelves preserve both ends and the saved recipe locks every other part',async()=>{
  const a=sheet('$base',0), b=sheet('$lower',16,20), c=sheet('upper',76,6), d=sheet('top',96,12);
  const group=[b,d,a,c], original=structuredClone(group);
  const row=await equalRow(group,1,active);
  assert.deepEqual(group,original);
  verify(row,20);
  assert.deepEqual([...row.order],[a,b,c,d]);
  assert.equal(row.moves.size,2);
  near(row.moves.get(b)[1]*1000,14);
  near(row.moves.get(c)[1]*1000,-6);
  row.before.forEach((h,i)=>near(h.mm,[6,40,14][i]));
  // The middle measurement must include both world translations.
  near(row.hits[1].points[0][1]*1000,50);
  near(row.hits[1].points[1][1]*1000,70);
  const recipe=rowRecipe({parts:[...group,{name:'Side'}]},row.order,1);
  assert.deepEqual(structuredClone(recipe),{
    lockParts:['top','$$base','Side'],
    steps:[{op:'scene_distribute',args:{parts:['$$base','$$lower','upper','top'],axis:'y',spacing:'surface'}}]
  });
});

test('a diagonal opening with 40 mm lateral separation needs 30 mm of axial space',async()=>{
  const b=sheet('b',70,10,50);
  const row=await equalRow([sheet('a',0),b,sheet('c',100,10,50)],1,active);
  verify(row,50);
  const [x,y,z]=row.moves.get(b);
  assert.equal(x,0);
  near(y*1000,-30);
  assert.equal(z,0);
});

test('projected overlap with forward surface witnesses can open into a balanced row',async()=>{
  const b=slope('b',7.9);
  const row=await equalRow([slope('a',0),b,slope('c',30)],1,active);
  near(row.before[0].mm,7.9/Math.SQRT2);
  verify(row,15/Math.SQRT2);
  near(row.moves.get(b)[1]*1000,7.1);
});

test('reject crossing, backward and transverse witnesses within overlapping bounds',async()=>{
  const a=slope('a',0), c=slope('c',30);
  for(const b of [slope('crossing',11,0,-10),slope('backward',3,4)]) {
    await assert.rejects(equalRow([a,b,c],1,active),/forward gap/);
  }
  const transverse=[sheet('a',0),sheet('b',7,10,12),sheet('c',30,10,12)];
  await assert.rejects(equalRow(transverse,1,active),/forward gap/);
});

test('yielding to a changed selection cancels a solve without mutating geometry',async()=>{
  let time=0;
  const busy=solver({now:()=>time+=20});
  const parts=[sheet('a',0),sheet('b',12),sheet('c',50)];
  const original=structuredClone(parts);
  assert.equal(await busy.equalRow(parts,1,()=>false),undefined);
  assert.deepEqual(parts,original);
});
