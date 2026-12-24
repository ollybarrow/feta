import assert from 'node:assert/strict';
import {readFileSync} from 'node:fs';
import test from 'node:test';
import {runInNewContext} from 'node:vm';

const path=new URL('../../src/operations/disassembly/viewer/gap_triangle.js',import.meta.url);
const pair=runInNewContext(readFileSync(path,'utf8')+'\ngapTriangle');
const base=[[0,0,0],[8,0,0],[0,8,0]];
const point=p=>[p,p,p];
const segment=(p,q)=>[p,q,p];
const dist=(p,q)=>Math.hypot(...p.map((x,i)=>x-q[i]));

function inspect(a,b,d,expected) {
  for(const reverse of [false,true]) {
    const best={d2:Infinity,points:null};
    if(reverse) pair(b,a,best);
    else pair(a,b,best);
    assert.ok(best.points);
    const [p,q]=reverse?[best.points[1],best.points[0]]:best.points;
    assert.ok(Math.abs(Math.sqrt(best.d2)-d)<1e-12);
    assert.ok(Math.abs(dist(p,q)-d)<1e-12);
    if(expected) {
      assert.ok(dist(p,expected[0])<1e-12);
      assert.ok(dist(q,expected[1])<1e-12);
    }
  }
}

test('a unique closest vertex projects inside a face of either winding',()=>{
  const wedge=[[2,1,-.3],[0,0,-3],[4,7,-4]];
  for(const tri of [base,base.slice().reverse()]) {
    inspect(tri,wedge,.3,[[2,1,0],wedge[0]]);
  }
  inspect(base,[[1,1,2],[3,1,2],[1,3,2]],2);
});

test('piercing a face interior and coplanar crossings both give contact',()=>{
  inspect(base,[[1,1,-1],[2,1,1],[1,3,1]],0);
  inspect(base,[[2,-1,0],[4,-1,0],[3,9,0]],0);
  inspect(base,[[1,1,0],[2,1,0],[1,2,0]],0);
  inspect(base,segment([2,1,-1],[2,1,1]),0,[[2,1,0],[2,1,0]]);
  inspect(base,point([4,4,0]),0);
});

test('skew edges, nearly parallel edges and collapsed faces keep witness order',()=>{
  const edge=segment([-1,0,0],[1,0,0]);
  for(const width of [2,1e-9]) {
    inspect(edge,segment([-.5,-width,.25],[.5,width,.25]),.25,[[0,0,0],[0,0,.25]]);
  }
  inspect(edge,segment([-.25,1,0],[.25,1,0]),1);
  inspect(edge,segment([2,0,0],[3,0,0]),1,[[1,0,0],[2,0,0]]);
  inspect(base,point([6,6,0]),Math.sqrt(8),[[4,4,0],[6,6,0]]);
  inspect(point([1,1,1]),point([4,5,1]),5,[[1,1,1],[4,5,1]]);
  inspect(point([0,0,0]),point([0,0,1e-8]),1e-8);
});

test('respect an existing best, including an inclusive distance bound and no input aliasing',()=>{
  const input=[[1,1,1],[2,1,3],[1,2,3]];
  const best={d2:1,points:null};
  pair(input,base,best);
  assert.deepEqual(structuredClone(best.points),[[1,1,1],[1,1,0]]);
  const saved=best.points;
  input[0][0]=7;
  pair(point([1,1,3]),base,best);
  assert.equal(best.points,saved);
  assert.equal(saved[0][0],1);
  assert.equal(best.d2,1);
  pair(point([1,1,.25]),base,best);
  assert.equal(best.d2,.0625);
  assert.notEqual(best.points,saved);
});

test('a batch of offset face interiors preserves gaps in world metres',()=>{
  for(let i=1;i<=10000;i++) {
    const t=i/10000, d=t*.001;
    const x=t*2+1, y=4-t;
    // Orthonormal rotation of the XY plane with a nonzero translation.
    const transform=([u,v,w])=>[1+u,2+.6*v-.8*w,3+.8*v+.6*w];
    const a=base.map(transform);
    const b=[[x,y,d],[x+1,y,d+1],[x,y+1,d+1]].map(transform);
    inspect(a,b,d,[transform([x,y,0]),b[0]]);
  }
});
