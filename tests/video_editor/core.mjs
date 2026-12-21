// Run with node tests/video_editor/core.mjs. No DOM, packages or render required.
import assert from 'node:assert/strict';
import {readFileSync} from 'node:fs';
import test from 'node:test';
import {runInNewContext} from 'node:vm';

const source = file => readFileSync(new URL('../../src/video_cli/editor/' + file, import.meta.url), 'utf8');
const size = [320, 240];
const parts = [{name:'Pin', color:'#0102F7'}, {name:'Key', color:'#FFABCD'}];
const film = {size, storyboard:{shots:[{frames:10}]}, frames:[{frame:0, parts}]};
const metrics = {height:1000, widths:{A:500, B:500}, kern:{}};
const makeTracker = runInNewContext(source('tracking.js') + '\nmakeTracker');

function track(pin, key = []) {
  const [width, height] = size;
  const data = new Uint8ClampedArray(width * height * 4);
  for (const [i, points] of [pin, key].entries()) {
    const rgb = parseInt(parts[i].color.slice(1), 16);
    for (const [x, y] of points) {
      data.set([rgb >> 16, rgb >> 8 & 255, rgb & 255, 255], 4 * (y * width + x));
    }
  }
  return makeTracker({data, width, height}, parts);
}

const left = {part:'Pin', box:[11,11,33,33]};
const right = {part:'Key', box:[276,11,33,33]};
const locate = (tracker, ...cards) => structuredClone(tracker.locate(cards));

test('pick handles fractional positions, first and last pixels, background and edges', () => {
  const {pick} = track([[0,0]], [[319,239]]);
  assert.equal(pick(0.99, 0.35), parts[0]);
  assert.equal(pick(319.9, 239.99), parts[1]);
  for (const p of [[10,10], [-0.1,0], [320,0], [319,240], [0,-1]]) {
    assert.equal(pick(...p), null);
  }
});

test('highlights span the selected part and stop at gaps and row boundaries', () => {
  const {highlight} = track([[0,0], [318,1], [319,1], [0,2], [2,2]], [[1,2]]);
  const spans = [];
  const ctx = {save() {}, restore() {}, fillRect(...args) { spans.push(args); }};
  highlight(ctx, parts[0]);
  assert.deepEqual(spans, [[0,0,1,1], [318,1,2,1], [0,2,1,1], [2,2,1,1]]);
});

test('a hollow part selects a visible pixel, and a fully occluded part has no pin', () => {
  const tracker = track([[130,120], [190,120]]);
  assert.equal(tracker.pick(160,120), null);
  assert.deepEqual(locate(tracker, left, right), [
    {status:'visible', pixels:2, target:[130,120]},
    {status:'hidden', pixels:0, target:null}
  ]);
});

test('a suppressed card cannot block a visible neighbour', () => {
  const tracker = track([[20,20]], [[30,20]]);
  assert.deepEqual(locate(tracker, left, right), [
    {status:'covered', pixels:1, target:null},
    {status:'visible', pixels:1, target:[30,20]}
  ]);
});

test('cue order breaks ties, but a second candidate can keep both cards visible', () => {
  const conflict = track([[285,20]], [[20,20]]);
  for (const order of [[left, right], [right, left]]) {
    const [first, second] = locate(conflict, ...order);
    assert.equal(first.status, 'visible');
    assert.equal(conflict.pick(...first.target).name, order[0].part);
    assert.equal(second.status, 'covered');
  }
  const alternate = track([[285,20], [305,200]], [[140,120]]);
  assert.deepEqual(locate(alternate, left)[0].target, [285,20]);
  assert.deepEqual(locate(alternate, left, right).map(p => p.target), [[305,200], [140,120]]);
});

function loadLayout(input, font) {
  return runInNewContext(source('layout.js') + '\n({card,validate})', {film:input, metrics:font, Blob});
}

const {card, validate} = loadLayout(film, metrics);
const cue = {part:'Pin', slot:'topLeft', text:'A', start:0, end:4};

test('cards use the same margins, detail rows and glyph advances as the renderer', () => {
  assert.deepEqual(Array.from(card(cue).box), left.box);
  assert.deepEqual(Array.from(card({...cue, slot:'topRight'}).box), right.box);
  const detail = card({...cue, detail:'BB', slot:'bottomRight'});
  assert.deepEqual(Array.from(detail.box), [272,181,37,48]);
  const kerned = loadLayout(film, {...metrics, kern:{AB:-100}});
  assert.equal(kerned.card({...cue, text:'AB'}).box[2], 40);
});

test('validate the entire film even if the editor contains only one frame', () => {
  const adjacent = {...cue, start:4, end:10, fade:3};
  const second = {...cue, part:'Key', slot:'middleLeft'};
  assert.equal(validate({accent:'#ed4218', cues:[cue, second, adjacent]}), '');
  assert.ok(validate({cues:[cue, {...second, slot:cue.slot}]}));
  assert.ok(validate({cues:[cue, {...second, part:cue.part}]}));
  assert.ok(validate({cues:[cue, {...adjacent, start:3}]}));
  const duplicate = loadLayout({...film, frames:[{frame:0, parts:[...parts, parts[0]]}]}, metrics);
  assert.ok(duplicate.validate({cues:[cue]}));
});

test('bad or unrenderable input returns an error before an edit is applied', () => {
  for (const diff of [
    {text:''}, {detail:null}, {text:'C'}, {text:'A'.repeat(15)}, {part:'Gone'},
    {slot:'top'}, {fade:3}, {start:-1}, {end:0}, {end:11}, {start:0.5}, {typo:true}
  ]) {
    const error = validate({cues:[{...cue, ...diff}]});
    assert.ok(typeof error === 'string' && error.length > 0, JSON.stringify(diff));
  }
  for (const plan of [null, {cues:[]}, {cues:[[cue]]}, {accent:'red', cues:[cue]}]) {
    assert.ok(validate(plan));
  }
});
