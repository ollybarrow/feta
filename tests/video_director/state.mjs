import assert from 'node:assert/strict';
import {readFileSync} from 'node:fs';
import test from 'node:test';
import {runInNewContext} from 'node:vm';

const code = ['camera','state'].map(name =>
  readFileSync(new URL('../../src/video_cli/director/' + name + '.js',import.meta.url),'utf8'));
const {createCamera,createEdit} = runInNewContext(code.join('\n')+'\n({createCamera,createEdit})',{Blob});
const camera = createCamera({center:[0,0,0],half:[1,1,1],parts:[]});
const a = {frames:3,from:[0,0,1],to:[15,0,2]};
const b = {frames:1,from:[20,0,1],to:[80,0,1]};
const create = () => createEdit(camera,{fps:10,size:[640,360],shots:[a,b]});

test('select the nearest endpoint, carry the local frame across a reorder and undo',() => {
  const edit = create();
  edit.seek(2);
  assert.equal(edit.state.key,'to');
  edit.arrange('later');
  assert.equal(edit.state.frame,3);
  assert.equal(edit.state.local,2);
  assert.deepEqual([...edit.state.cuts],[0,1]);
  edit.restore(true);
  assert.equal(edit.state.frame,2);
  edit.restore(false);
  edit.arrange('remove');
  assert.equal(edit.state.frame,0);
  assert.equal(edit.state.count,1);
  edit.arrange('remove');
  assert.equal(edit.state.count,1);
});

test('a new shot continues the last visible pose of a still, copies edit independently',() => {
  const edit = create();
  edit.seek(3);
  edit.arrange('add');
  assert.equal(edit.state.frame,4);
  assert.equal(edit.state.shot.frames,20);
  assert.deepEqual([...edit.state.shot.from],b.from);
  edit.arrange('copy');
  edit.change(shot => shot.from[0] = 15);
  assert.equal(edit.state.board.shots[2].from[0],20);
  assert.equal(edit.state.shot.to[0],20);
  assert.equal(edit.state.shot.from[0],15);
});

test('a drag is one undo step, failed edits preserve history and valid branching clears redo',() => {
  const edit = create(), gesture = {};
  for (let i=1;i<=8;i++) edit.change(shot => shot.from[0]=i,gesture);
  assert.equal(edit.undo,1);
  edit.restore(true);
  assert.equal(edit.state.shot.from[0],0);
  assert.throws(() => edit.change(shot => shot.frames=0),/frames/);
  assert.throws(() => edit.replace({fps:0}),/storyboard/);
  assert.equal(edit.redo,1);
  edit.restore(false);
  assert.equal(edit.state.shot.from[0],8);
  edit.restore(true);
  edit.arrange('copy');
  assert.equal(edit.redo,0);
  edit.seek(99);
  assert.equal(edit.state.frame,6);
});

test('changing duration trims the playhead and later shots, never the motion clock',() => {
  const edit = create();
  edit.seek(2);
  edit.change(shot => shot.frames=1);
  assert.deepEqual([...edit.state.cuts],[0,1]);
  assert.equal(edit.state.frame,0);
  edit.seek(1);
  assert.equal(edit.state.key,'from');
  assert.equal(edit.state.index,1);
  assert.throws(() => edit.change(shot => shot.frames=6000),/ten minutes/);
  assert.equal(edit.state.count,2);
});

test('camera moves overwrite the end key and preserve native full-turn sampling', () => {
  const edit = create();
  edit.seek(3);
  edit.change(shot => shot.from[0]=3291.12345);
  edit.move('orbit');
  const {shot} = edit.state;
  assert.equal(shot.frames,20);
  assert.equal(shot.to[0]-shot.from[0],-360);
  assert.equal(camera.key(shot,19)[0],shot.to[0]+18);
  edit.move('push');
  assert.equal(edit.state.shot.to[2],1.35);
  assert.equal(edit.state.shot.easing,'smooth');
  edit.move('hold');
  assert.deepEqual([...edit.state.shot.from],[...edit.state.shot.to]);
});
