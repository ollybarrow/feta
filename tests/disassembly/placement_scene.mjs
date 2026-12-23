// Exercise the same canonical, metre-based shape definitions as the WebGL viewer.
import assert from 'node:assert/strict';
import {readFileSync} from 'node:fs';
import test from 'node:test';
import {runInNewContext} from 'node:vm';

const script=new URL('../../src/operations/disassembly/viewer/placement_scene.js',import.meta.url);
const place=runInNewContext(readFileSync(script,'utf8')+'\nplacedScene',{structuredClone});
const delta=[1,-2,.25];
const centre=[.25,2,0], next=[1.25,0,.25];
const zero=[0,0,0];
const box={type:'box',center:centre,size:[.25,1,1]};

function scene(shape) {
  return {version:1,name:'Fixture',parts:[
    {name:'Fixed',shape:box},
    {name:'$B',color:'#ffaa00',material:{roughness:.5},shape}
  ]};
}
function check(shape,patch,offset=delta) {
  const input=scene(shape), before=structuredClone(input);
  const moved=place(input,'$B',offset);
  const expected=structuredClone(input);
  expected.parts[1].shape={...shape,...patch};
  // Compare in this realm while checking detachment on the actual result below.
  assert.deepEqual(structuredClone(moved),expected);
  moved.parts[0].shape.size[0]=7;
  moved.parts[1].material.roughness=.1;
  assert.deepEqual(input,before);
}

test('native origins move while axes, profiles and hole coordinates stay local',()=>{
  check(box,{center:next});
  check({type:'ellipsoid',radii:[1,2,3],segments:32,center:centre},{center:next});
  check({type:'lathe',origin:centre,axis:[0,1,0],profile:[[0,1],[2,1]]},{origin:next});
  check({type:'profile_extrusion',plane:'xz',origin:centre,distance:2,tolerance:.001,
    profile:{type:'rectangle',center:[1,1],size:[5,5]},
    holes:[{type:'circle',center:[1,1],radius:1}]},{origin:next});
});

test('indexed geometry and loft or spline controls move in world space',()=>{
  const positions=[zero,centre,[0,0,2]], shifted=[delta,next,[1,-2,2.25]];
  check({type:'mesh',positions,indices:[0,1,2],normals:[[1,0,0],[1,0,0],[1,0,0]],
    texcoords:[[0,0],[0,1],[1,1]]},{positions:shifted});
  const sections=[positions,[[1,0,0],[1.25,2,0],[1,0,2]]];
  const translated=[shifted,[[2,-2,.25],[2.25,0,.25],[2,-2,2.25]]];
  check({type:'section_loft',sections,cap_start:true,cap_end:false},{sections:translated});
  check({type:'spline_surface',grid:sections,tolerance:.001,u:[0,.2,1],flip:true},{grid:translated});
  const rings=[{center:zero,radius:[1,2]},{center:centre,radius:[2,1],twist:.3}];
  check({type:'loft',rings},{rings:[{...rings[0],center:delta},{...rings[1],center:next}]});
});

test('nested patterns move both axes of rotation and the seed part exactly once',()=>{
  const inner={type:'radial_pattern',origin:centre,axis:[0,1,0],count:4,shape:box};
  const outer={type:'radial_pattern',origin:zero,axis:[1,0,0],count:2,shape:inner};
  check(outer,{origin:delta,shape:{...inner,origin:next,shape:{...box,center:next}}});
});

test('opaque mesh_buffer preserves origin, scale and compressed data',()=>{
  const buffer={type:'mesh_buffer',origin:[1000,1,0],offset:[.01,0,.125],scale:[1,2,1],data:'opaque'};
  check(buffer,{offset:[(1000+.01+1)-1000,-2,.375]});
});

test('rejects ambiguous, noncanonical, invalid and out-of-bounds placements',()=>{
  const input=scene(box);
  for(const offset of [null,[],[1,2],new Array(3),[1,NaN,2],[1,2,Infinity],['1',2,3],[1e9,1,1]])
    assert.throws(()=>place(input,'$B',offset));
  assert.throws(()=>place(input,'other',delta),/one named part/);
  assert.throws(()=>place({...input,parts:[...input.parts,input.parts[1]]},'$B',delta),/one named part/);
  assert.throws(()=>place({...input,unit:'mm'},'$B',delta),/metres/);
  assert.throws(()=>place(scene({type:'future'}),'$B',delta),/Unsupported/);
  for(const shape of [
    {type:'mesh',positions:[zero,[0,-1e9,0]]},
    {type:'mesh_buffer',origin:zero,offset:[1e9,0,0]},
    {type:'spline_surface',grid:[[zero,[2,NaN,1]]]},
    {type:'radial_pattern',origin:zero,shape:{...box,center:[0,1,1e9]}}
  ]) {
    const original=structuredClone(shape);
    assert.throws(()=>place(scene(shape),'$B',delta),/coordinate bounds/);
    assert.deepEqual(shape,original);
  }
});
