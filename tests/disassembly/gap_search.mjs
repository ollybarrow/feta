import assert from 'node:assert/strict';
import {readFileSync} from 'node:fs';
import test from 'node:test';
import {runInNewContext} from 'node:vm';

const source=['gap_triangle','gap_search'].map(file=>readFileSync(new URL(
  '../../src/operations/disassembly/viewer/'+file+'.js',import.meta.url),'utf8')).join('\n');
const {gapTriangle,gapPair,solveGap}=runInNewContext(
  source+'\n;({gapTriangle,gapPair,solveGap})',{setTimeout});
const zero=[0,0,0];
function mesh(faces,center=zero) {
  const xyz=Float64Array.from(faces.flat(2));
  const indices=Uint32Array.from({length:xyz.length/3},(_,k)=>3*k);
  return {center,geometry:{indices,xyz}};
}

test('nearest witnesses on translated meshes agree with exhaustive triangle search',()=>{
  let seed=891;
  const sample=()=>((seed=seed*16807%2147483647)/2147483647-.5)*.005;
  function surface() {
    return Array.from({length:22},(_,i)=>
      Array.from({length:3},()=>[sample()+i*.002,sample(),sample()]));
  }
  const a=surface(), b=surface(), offset=[.003,-.01,.001];
  const pair=gapPair(mesh(a),mesh(b,offset));
  for(let i=0;i<12;i++) {
    const shift=[sample()*15,sample()*7,sample()];
    const result=pair.measure(shift), best={d2:Infinity,points:null};
    for(const tri of b) {
      const moved=tri.map(p=>p.map((v,k)=>v+offset[k]+shift[k]));
      for(const fixed of a) gapTriangle(fixed,moved,best);
    }
    assert.ok(Math.abs(result.mm-Math.sqrt(best.d2)*1000)<1e-8);
  }
});

test('the solver holds other axes fixed on both sides, including a diagonal gap',async()=>{
  const face=[[0,0,0],[.01,0,0],[0,.01,0]];
  for(const direction of [-1,1]) {
    const pair=gapPair(mesh([face]),mesh([face],[0,.014,.02*direction]));
    const shift=[0,-.001,0], initial=pair.measure(shift);
    assert.ok(Math.abs(initial.mm-Math.hypot(3,20))<1e-9);
    assert.equal(pair.directions(shift)[0],null);
    for(const mm of [3,5,30]) {
      const move=await solveGap(pair,shift,2,mm,initial,()=>true);
      assert.equal(move.shift[0],0);
      assert.equal(move.shift[1],-.001);
      assert.ok(Math.abs(move.result.mm-mm)<.00011);
      assert.ok(Math.abs((move.shift[2]*1000+direction*20)-direction*Math.sqrt(mm*mm-9))<.001);
    }
    await assert.rejects(solveGap(pair,shift,2,2,initial,()=>true),/too small/);
    await assert.rejects(solveGap(pair,shift,0,5,initial,()=>true),/Separate/);
    assert.equal(await solveGap(pair,shift,2,40,initial,()=>false),undefined);
  }
});

test('zero targets stop at first contact and a later move can reopen the gap',async()=>{
  const part=mesh([[[0,0,0],[.01,0,0],[0,.01,0]]]);
  const pair=gapPair(part,part);
  const shift=[0,0,.04];
  const contact=await solveGap(pair,shift,2,0,pair.measure(shift),()=>true);
  assert.equal(contact.result.mm,0);
  const open=await solveGap(pair,contact.shift,2,6,contact.result,()=>true);
  assert.equal(open.result.mm,6);
  assert.throws(()=>gapPair(part,{geometry:{indices:{length:96000}}}),/32,000/);
});
