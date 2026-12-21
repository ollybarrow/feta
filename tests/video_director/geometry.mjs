import assert from 'node:assert/strict';
import {readFileSync} from 'node:fs';
import test from 'node:test';
import {runInNewContext} from 'node:vm';

const source = readFileSync(new URL('../../src/video_cli/director/geometry.js',import.meta.url),'utf8');
const createGeometry = runInNewContext(source + '\ncreateGeometry',{atob});
const encode = array => Buffer.from(array.buffer).toString('base64');
const moving = {start:3,count:3,center:[1,1,0],half:[1,1,0]};
const fixed = {start:0,count:3,center:[-4,0,5],half:[1,1,0]};
const points = [[-5,-1,5],[-3,-1,5],[-5,1,5],[0,0,0],[2,0,0],[0,2,0]];
const rest = [1,0,0,0,1,0,0,0,1,0,0,0];
// Rotate the right triangle 45 degrees and scale it by √2. Its transformed
// vertices are [3,2,1], [5,4,1], [1,4,1]. Its rest center would map to [3,4,1].
const tilt = [1,1,0,-1,1,0,0,0,1,3,2,1];
const scene = {
  vertices:encode(new Float32Array(points.flatMap(xyz => [...xyz,0,0,1,0,0]))),
  indices:encode(new Uint32Array([0,1,2,3,4,5])),
  parts:[fixed,moving],
  motion:{frames:2,tracks:[null,encode(new Float32Array([...rest,...tilt]))]}
};
const geometry = createGeometry(scene);

test('track the actual posed vertices of an asymmetric part and hold after the clip',() => {
  assert.deepEqual([...geometry.center(moving,0)],moving.center);
  assert.deepEqual([...geometry.center(moving,1)],[3,3,1]);
  assert.deepEqual([...geometry.center(moving,99)],[3,3,1]);
  assert.deepEqual([...geometry.center(fixed,99)],fixed.center);
  assert.deepEqual([...createGeometry({...scene,motion:null}).pose(moving,1)],rest);
});

test('depth contains every mesh even if an off-centre close-up follows only one',() => {
  const focus = [3,3,1];
  const depth = toward => geometry.depth({focus,toward,width:.1},1);
  assert.ok(depth([0,0,1]) > 4);
  assert.ok(depth([1,0,0]) > 8);
  assert.ok(depth([0,1,0]) > 4);
});
