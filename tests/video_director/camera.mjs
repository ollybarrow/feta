import assert from 'node:assert/strict';
import {readFileSync} from 'node:fs';
import test from 'node:test';
import {runInNewContext} from 'node:vm';

const source = readFileSync(new URL('../../src/video_cli/director/camera.js', import.meta.url), 'utf8');
const createCamera = runInNewContext(source + '\ncreateCamera', {Blob});
const part = {name:'Button', center:[2,3,1], half:[1,0.5,1]};
const scene = {center:[1,2,0], half:[4,3,3], parts:[part], motion:null};
const {normalize, validate, key, fit, view} = createCamera(scene);
const shot = {frames:5, from:[0,0,1], to:[90,0,2]};
const board = {size:[640,320], fps:24, shots:[shot]};
const plan = edit => ({...board, shots:[{...shot, ...edit}]});

function near(actual, expected) {
  assert.ok(Math.abs(actual - expected) < 1e-5, actual + ' ≠ ' + expected);
}

test('implicit defaults and null focus round trip as editable, independent copies', () => {
  const input = {...board, shots:[shot, {...shot, focus:null}, {...shot, focus:'Button'}]};
  assert.equal(validate(input), '');
  const copy = normalize(input);
  const defaults = {...shot, anchor:[0.5,0.5], easing:'smooth', background:'studio'};
  assert.deepEqual(structuredClone(copy.shots), [defaults, defaults, {...defaults,focus:'Button'}]);
  copy.size[0] = copy.shots[0].from[0] = copy.shots[0].anchor[0] = 12;
  assert.equal(board.size[0], 640);
  assert.equal(shot.from[0], 0);
  assert.equal(copy.shots[1].anchor[0], 0.5);
});

test('reject invalid dimensions, shot counts, runtime, frame rates and unknown fields', () => {
  const still = {...shot, to:shot.from};
  assert.equal(validate({size:[4096,2160], fps:60, shots:[{...still, frames:36000}]}), '');
  assert.equal(validate({size:[64,64], fps:24, shots:Array(128).fill(still)}), '');
  for (const edit of [
    {fps:0}, {fps:61}, {fps:2.5}, {fps:'24'}, {size:[128,129]}, {size:[4096,2162]}, {size:[64,4098]},
    {size:[62,62]}, {size:[64,64,64]}, {size:null}, {size:[NaN,64]}, {shots:[]}, {shots:[null]},
    {shots:Array(129).fill(shot)}, {shots:[{...still, frames:14400}, shot]}, {extra:1}
  ]) assert.ok(validate({...board,...edit}), JSON.stringify(edit));
  assert.ok(validate(null));
  const animated = createCamera({...scene, motion:{fps:24}});
  assert.equal(animated.validate(board), '');
  assert.match(animated.validate({...board,fps:30}), /24 fps/);
});

test('require native shot values, opaque backgrounds and exact unique focus names', () => {
  assert.equal(validate(plan({from:[-3600,-89.9,0.1], to:[3600,89.9,20], easing:'linear',
                              background:'#01FaEF', focus:'Button', anchor:[0,1]})), '');
  for (const edit of [
    {unknown:true}, {frames:0}, {frames:0.5}, {frames:36001}, {frames:'5'},
    {from:null}, {from:[0,0]}, {from:[3601,0,1]}, {to:[0,-90,1]}, {to:[0,0,0]},
    {to:[0,0,21]}, {to:[0,'0',1]}, {to:[Infinity,0,1]}, {to:[0,0,1,0]},
    {anchor:null}, {anchor:[0.5]}, {anchor:[-1,0]}, {anchor:[0,1.1]}, {anchor:[null,0]},
    {easing:'ease'}, {easing:null}, {background:null}, {background:'transparent'},
    {background:'#abcdef00'}, {background:['#abcdef']}, {background:'#xyz000'},
    {focus:'button'}, {focus:' '}, {focus:' Button'}, {focus:1}
  ]) assert.match(validate(plan(edit)), /Shot 1/, JSON.stringify(edit));
  const duplicate = createCamera({...scene, parts:[part,part,part]});
  assert.ok(duplicate.validate(plan({focus:'Button'})));
  assert.equal(duplicate.validate(plan({focus:null})), '');
});

test('count normalized UTF-8 bytes, including defaults on export', () => {
  const blank = plan({focus:''});
  const available = 262144 - Buffer.byteLength(JSON.stringify(normalize(blank)));
  const name = 'é'.repeat(Math.floor(available / 2)) + 'x'.repeat(available % 2);
  for (const focus of [name, name + 'x']) {
    const api = createCamera({...scene,parts:[{...part,name:focus}]});
    assert.equal(api.validate(plan({focus})) === '', focus === name);
  }
});

test('linear whole turns skip the repeated seam, including reversed and multiple turns', () => {
  const turn = {...shot, frames:4, easing:'linear', to:[720,0,1]};
  assert.deepEqual([0,1,2,3].map(i => key(turn,i)[0]), [0,180,360,540]);
  assert.equal(key({...turn,to:[-360,0,1]},3)[0], -270);
  near(key({...turn,from:[0.1,0,1],to:[360.1,0,1]},3)[0], 270.1);
  assert.deepEqual([...key({...turn,to:[360,0,2]},3)], [360,0,2]);
  assert.deepEqual([...key({...turn,to:[360,5,1]},3)], [360,5,1]);
  assert.equal(key({...turn,to:[340,0,1]},3)[0], 340);
  assert.equal(key({...turn,easing:'smooth'},3)[0], 720);
});

test('smoothstep changes all three values and one-frame cuts sample only the start', () => {
  const dolly = {...shot,from:[0,-8,1],to:[320,8,3]};
  assert.deepEqual([...key(dolly,1)], [50,-5.5,1.3125]);
  assert.deepEqual([...key({...dolly,frames:1},0)], dolly.from);
  assert.deepEqual([...key({...dolly,frames:1,easing:'linear'},0)], dolly.from);
});

test('fit uses all sampled directions, the selected bounds and the output aspect', () => {
  const target = {...shot,focus:'Button'};
  const width = fit(board,target);
  // The widest projection occurs at 45 degrees in the middle of the shot.
  near(width, 2.16 * Math.SQRT2);
  near(fit(board,{...target,frames:1}), 2.16);
  near(fit(board,shot), 2.16 * 3 * 2);
  near(fit({...board,size:[320,640]},shot), 2.16 * (4+3)/Math.SQRT2);
  near(view(board,target,0,width).width, width);
  near(view(board,target,4,width).width, width/2);
  const point = createCamera({...scene,parts:[{...part,half:[0,0,0]}]});
  assert.match(point.validate(plan({focus:'Button'})), /bounds/);
});

test('gltf axes, top-left anchor and posed center match orthographic projection', () => {
  const front = view(board,shot,0,6);
  assert.deepEqual([...front.focus], scene.center);
  const side = view(board,shot,4,6);
  near(side.right[2], -1);
  near(side.toward[0], 1);
  near(side.up[1], 1);
  const target = {...shot,focus:'Button', from:[35,30,1.25], anchor:[0.2,0.8]};
  const width = fit(board,target);
  for (const posed of [undefined, [3,-2,1]]) {
    const frame = view(board,target,0,width,posed);
    const offset = (posed ?? part.center).map((n,i) => n - frame.focus[i]);
    const project = axis => offset.reduce((sum,n,i) => sum + n*axis[i],0) / frame.width;
    near(frame.toward[1], 0.5);
    near(0.5 + project(frame.right), 0.2);
    near(0.5 - 2*project(frame.up), 0.8);
    near(project(frame.toward), 0);
    near(frame.width, width/1.25);
  }
});
