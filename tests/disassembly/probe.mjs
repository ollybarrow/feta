// Probe the same typed geometry and orthographic basis as the WebGL viewer.
import assert from 'node:assert/strict';
import {readFileSync} from 'node:fs';
import test from 'node:test';
import {runInNewContext} from 'node:vm';

const sources=['renderer','thumbnails','motion_mesh','probe']
  .map(name=>readFileSync(new URL('../../src/operations/disassembly/viewer/'+name+'.js',import.meta.url),'utf8'))
  .join('\n');
const parts=[];
const {surfaceProbe,thumbnailSource,motionGeometry}=runInNewContext(sources+
  '\n({surfaceProbe,thumbnailSource,motionGeometry})',{parts});
const axes=[[1,0,0],[0,1,0],[0,0,1]];
const mid=[0,0,0];

function mesh(positions,indices,software=false,center=mid) {
  const p={positions,indices,center,half:[1,1,1]};
  if(software) p.stream=motionGeometry(p,0);
  thumbnailSource(p);
  p.geometry=p.tile;
  return p;
}
function probe(part,x,y,snap=true,pixel=[x,y],basis=axes,offset=mid) {
  const hit={part,u:pixel[0]/200,v:pixel[1]/200};
  return surfaceProbe(hit,basis,offset,100,200,200,x,y,snap);
}
function near(actual,expected) {
  for(let i=0;i<3;i++) assert.ok(Math.abs(actual[i]-expected[i])<1e-7,
    'expected '+expected+' got '+actual);
}

test('subpixel intersection uses frontmost depth for either face orientation',()=>{
  // A near sloping face with z=x+2y and a flat rear face.
  const p=mesh([[0,0,0],[1,0,1],[0,1,2],[0,0,-1],[1,0,-1],[0,1,-1]],[3,4,5,2,1,0]);
  parts.splice(0,parts.length,p);
  const hit=probe(p,120.25,69.75,false,[120.5,69.5]);
  assert.equal(hit.kind,'surface');
  near(hit.pointM,[.2025,.3025,.8075]);
  const edge=probe(p,99.9,90,false,[100.25,90]);
  near(edge.pointM,[.0025,.1,.2025]);
  assert.equal(probe(p,80,80),null);
  assert.equal(probe(null,100,100),null);
});

test('visible snaps exclude unused vertices and hidden corners in the same mesh',()=>{
  const points=[[.04,.02,.5],[0,0,0],[1,0,0],[0,1,0],[.03,.02,-.01],[1,0,-.01],[0,1,-.01]];
  for(const software of [false,true]) {
    const p=mesh(points,[1,2,3,4,5,6],software,[.5,.5,0]);
    parts.splice(0,parts.length,p);
    const hit=probe(p,104,98);
    assert.equal(hit.kind,'vertex');
    near(hit.pointM,[0,0,0]);
    near(probe(p,104,98,false).pointM,[.04,.02,0]);
    assert.equal(probe(p,109,95).kind,'surface');
  }
});

test('another part can cover a snap vertex without covering the cursor',()=>{
  const p=mesh([[0,0,0],[1,0,0],[0,1,0]],[0,1,2]);
  const cover=mesh([[-.02,-.02,.1],[.02,-.02,.1],[0,.02,.1]],[0,1,2]);
  parts.splice(0,parts.length,p,cover);
  const hit=probe(p,105,98);
  assert.equal(hit.kind,'surface');
  near(hit.pointM,[.05,.02,0]);
  assert.equal(probe(p,100,100),null);
});

test('orbit and pan invalidate cached projection and return world coordinates',()=>{
  const p=mesh([[3,4,5],[3,4,4],[3,5,5]],[0,1,2],false,[3,4,5]);
  parts.splice(0,parts.length,p);
  assert.equal(probe(p,100,100,false,[100,100],axes,[3,4,5]),null);
  const side=[[0,0,-1],[0,1,0],[1,0,0]];
  const at=offset=>probe(p,110,90,false,[110,90],side,offset);
  near(at([-5,4,3]).pointM,[3,4.1,4.9]);
  near(at([-4.5,4.25,3]).pointM,[3,4.35,4.4]);
});

test('short vertical and diagonal spans leave both endpoint badges readable',()=>{
  const script=readFileSync(new URL('../../src/operations/disassembly/viewer/dimension.js',import.meta.url),'utf8');
  const place=runInNewContext(script+'\nlabelPosition');
  for(const [x,y,u,v] of [[447,424,455,368],[803,400,850,402],[329,390,341,399]]) {
    const [cx,cy]=place(x,y,u,v,88,890,720);
    assert.ok(cx>44 && cx<846 && cy>14 && cy<706);
    for(const [a,b] of [[x,y],[u,v],[x-17,y-24],[u+17,v-24]]) {
      assert.ok(Math.abs(a-cx)>44+12 || Math.abs(b-cy)>14+12);
    }
  }
});
