// Optional integration test. Build Feta or point FETA_BIN at a freshly built binary.
// Run with node --test tests/video_director/parity.mjs.
import assert from 'node:assert/strict';
import {execFileSync} from 'node:child_process';
import {existsSync, mkdtempSync, readFileSync, rmSync} from 'node:fs';
import {tmpdir} from 'node:os';
import {join, resolve} from 'node:path';
import test from 'node:test';
import {fileURLToPath} from 'node:url';
import {runInNewContext} from 'node:vm';

const root = fileURLToPath(new URL('../../', import.meta.url));
const binary = process.env.FETA_BIN ? resolve(process.env.FETA_BIN) : join(root,'target/debug/feta');
const skip = !process.env.FETA_BIN && !existsSync(binary) && 'Build Feta or set FETA_BIN first.';

function preview(html) {
  const data = html.match(/<script id="project" type="application\/json">([^<]+)<\/script>/);
  assert.ok(data, 'Missing Director project');
  const {scene, storyboard} = JSON.parse(data[1]);
  // Evaluate only the two local modules that feed the viewport, never scene content.
  const modules = ['camera.js','geometry.js'].map(file => {
    const source = readFileSync(join(root,'src/video_cli/director',file), 'utf8');
    assert.ok(html.includes(source), 'Rebuild Feta to embed the current ' + file);
    return source;
  });
  const {createCamera, createGeometry} = runInNewContext(
    modules.join('\n') + '\n({createCamera,createGeometry})', {Blob, atob});
  const camera = createCamera(scene);
  assert.equal(camera.validate(storyboard), '');
  const board = camera.normalize(storyboard);
  const geometry = createGeometry(scene);
  const lens = scene.parts.find(p => p.name === board.shots[1].focus);
  assert.equal(lens.name, 'Lens glass');
  const cut = board.shots[0].frames;
  assert.ok(geometry.center(lens,cut)[2] - lens.center[2] > 0.05, 'Expected extended lens at cut');
  return frame => {
    const close = frame >= cut;
    const shot = board.shots[close ? 1 : 0];
    const center = close ? geometry.center(lens,frame) : undefined;
    return camera.view(board, shot, close ? frame-cut : frame, camera.fit(board,shot), center);
  };
}

test('Director matches native passes across the cut to the retracting Ember lens', {skip}, t => {
  const dir = mkdtempSync(join(tmpdir(), 'feta-director-'));
  t.after(() => rmSync(dir, {recursive:true, force:true}));
  const video = (...flags) => execFileSync(binary, [
    'video', 'examples/video/ember-studio.json', '--motion', 'examples/video/ember-motion.json',
    '--storyboard', 'examples/video/ember-passes.json', '--size', '160x90', ...flags
  ], {cwd:root});
  const page = join(dir,'director.html');
  const passes = join(dir,'passes');
  video('--director',page);
  const view = preview(readFileSync(page,'utf8'));
  video('--passes',passes,'--range','10:15');
  const {frames} = JSON.parse(readFileSync(join(passes,'manifest.json'),'utf8'));
  assert.deepEqual(frames.map(f => f.shot), [0,1,1,1,1]);
  for (const {frame,camera} of frames) {
    const {right,up,toward,focus,width} = view(frame);
    const actual = {right_gltf:right, up_gltf:up, toward_camera_gltf:toward, target_gltf:focus, width};
    for (const [key,value] of Object.entries(actual)) {
      const expected = [camera[key]].flat();
      const observed = [value].flat();
      assert.equal(observed.length, expected.length);
      for (const [i,n] of observed.entries()) {
        assert.ok(Math.abs(n - expected[i]) < 1e-6, 'Frame ' + frame + ' ' + key + ': ' + n + ' vs ' + expected[i]);
      }
    }
  }
});
