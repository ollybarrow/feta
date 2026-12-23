// Exercise the actual standalone viewer code without timing thresholds or a GPU.
import assert from 'node:assert/strict';
import {readFileSync} from 'node:fs';
import test from 'node:test';
import {runInNewContext} from 'node:vm';

const sources=['mesh','handler','motion_raster','motion_mesh','motion_room','motion']
  .map(name=>readFileSync(new URL('../../src/operations/disassembly/viewer/'+name+'.js',import.meta.url),'utf8'))
  .join('\n');
const room={x:0,wall:-.074,floor:-1.4,size:1};
const ctx={createImageData:(w,h)=>({data:new Uint8ClampedArray(4*w*h)})};
const parts=[],payload={};
const env={ctx,parts,payload,mount:{room},zero:[0,0,0],sub:(a,b)=>a.map((v,i)=>v-b[i])};
const api=runInNewContext(sources+'\n({motionGeometry,motionBuffer,motionPart,motionTriangle,'
  +'motionRoom,motionFilter,motionLight,motionShade,roomMesh,drawHandler,softwareMotion})',env);

test('the moving canvas is limited to software drivers and bounded models',()=>{
  const gl=driver=>({getExtension:()=>null,getParameter:()=>driver});
  for(const name of ['ANGLE (SwiftShader Device)','Mesa llvmpipe','softpipe'])
    assert.ok(api.softwareMotion(gl(name)));
  assert.equal(api.softwareMotion(gl('Apple M3')),false);
  assert.equal(api.softwareMotion(gl('WebKit WebGL')),false);
  parts.push({indices:{length:120003}});
  assert.equal(api.softwareMotion(gl('SwiftShader')),false);
  parts.pop();
});

test('adjacent triangles cover pixel centres once and interpolate depth through occlusion',()=>{
  const f=api.motionBuffer(8,6);
  f.depth.fill(-Infinity);
  api.motionTriangle(f,-1,-1,-3,7,-1,5,-1,5,9,10,1);
  api.motionTriangle(f,7,5,17,7,-1,5,-1,5,9,20,2);
  for(let y=0;y<5;y++) for(let x=0;x<7;x++) {
    const i=y*8+x;
    assert.equal(f.depth[i],x+2*y);
    assert.ok(f.ids[i]===1 || f.ids[i]===2);
  }
  api.motionTriangle(f,-1,-1,5,7,-1,5,-1,5,5,30,255);
  assert.equal(f.ids[1],255);
  assert.equal(f.color[3*8],10);
  assert.equal(f.ids[7],0);
  assert.equal(f.ids[5*8],0);
});

test('a rotated part uses the same projection as the WebGL camera',()=>{
  const frame=api.motionBuffer(81,61);
  frame.axes=[[1,0,0],[0,1,0],[0,0,1]];
  frame.origin=[3,2,1];
  frame.scale=10;
  frame.depth.fill(-Infinity);
  const part={center:[3,3,3],moved:[3,2,5],tilt:Math.PI/2,rgb:[.1,.3,.5],
    indices:[0,1,2,0,2,3],positions:[[2,3,2],[4,3,2],[4,3,4],[2,3,4]]};
  part.stream=api.motionGeometry(part,4);
  assert.equal(part.stream.xyz.length,12);
  api.motionPart(frame,part);
  assert.equal(frame.ids.filter(x=>x===5).length,400);
  assert.equal(frame.depth[30*81+40],4);
  assert.equal(frame.ids[41*81+40],0);
});

test('the same shadow texel only darkens a receiver behind the part',()=>{
  const frame=api.motionBuffer(33,33);
  frame.axes=[[1,0,0],[0,1,0],[0,0,1]];
  frame.origin=[0,0,0];
  frame.scale=10;
  api.motionRoom(room)(frame);
  const i=16*33+16, map=api.motionLight(room), texel=frame.light[i];
  assert.equal(texel,96+192*Math.floor(56+1.4*160/5.2));
  const wall=frame.color[i];
  map.depth[texel]=.15;
  api.motionFilter(map);
  frame.receivers[i]=.2;
  api.motionShade(frame,map);
  assert.equal(frame.color[i],wall);
  frame.receivers[i]=0;
  api.motionShade(frame,map);
  assert.ok((frame.color[i]&255)<(wall&255));
});

test('reusing the articulated mesh never retains a previous pose or shifts a grip',()=>{
  const cached=api.roomMesh(),fast=api.roomMesh(7,5);
  for(const time of [0,1.35,3.85,5.45,7.3,9.3,0]) {
    const fresh=api.roomMesh(), at=[0,0,.089];
    const {grips}=api.drawHandler(fresh,room,at,time);
    api.drawHandler(cached,room,at,time);
    assert.deepEqual(cached.data,fresh.data);
    assert.deepEqual(api.drawHandler(fast,room,at,time).grips,grips);
    assert.ok(fast.data.length<fresh.data.length);
  }
});
