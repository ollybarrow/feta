// Match inspect/video/{storyboard,framing,playback}.rs. Scene bounds are from
// the first pose. A moving subject can change the target but never the fit.
function createCamera(scene) {
  const parts = new Map();
  for (const part of scene.parts) parts.set(part.name, parts.has(part.name) ? null : part);
  const subject = shot => shot.focus == null ? scene : parts.get(shot.focus);
  const f32 = Math.fround;

  function normalize(board) {
    const shots = board.shots.map(({frames, from, to, easing = 'smooth', anchor = [0.5,0.5],
                                   background = 'studio', focus}) => {
      const shot = {frames, from:[...from], to:[...to], easing, anchor:[...anchor], background};
      if (focus != null) shot.focus = focus;
      return shot;
    });
    return {fps:board.fps, size:[...board.size], shots};
  }

  function fields(value, names) {
    return value && typeof value === 'object' && !Array.isArray(value) &&
      Object.keys(value).every(k => names.includes(k));
  }

  function vector(value, length) {
    return Array.isArray(value) && value.length === length && [...value].every(Number.isFinite);
  }

  function shotError(shot) {
    if (!fields(shot, ['frames','from','to','easing','anchor','background','focus']))
      return 'Expected a shot with known fields.';
    if (!Number.isInteger(shot.frames) || shot.frames < 1 || shot.frames > 36000)
      return 'Use 1–36000 whole frames.';
    for (const pose of [shot.from, shot.to]) {
      if (!vector(pose,3) || Math.abs(pose[0]) > 3600 || Math.abs(pose[1]) > 89.9 ||
          pose[2] < 0.1 || pose[2] > 20) return 'Use yaw ±3600°, pitch ±89.9° and zoom 0.1–20.';
    }
    if ('easing' in shot && !['smooth','linear'].includes(shot.easing)) return 'Use smooth or linear easing.';
    if ('anchor' in shot && (!vector(shot.anchor,2) || shot.anchor.some(n => n < 0 || n > 1)))
      return 'Use two anchor coordinates in 0–1.';
    if ('background' in shot && shot.background !== 'studio' &&
        (typeof shot.background !== 'string' || !/^#[0-9a-f]{6}$/i.test(shot.background)))
      return 'Use studio or an opaque #RRGGBB background.';
    if (shot.focus != null && (typeof shot.focus !== 'string' || !shot.focus.trim() || !subject(shot)))
      return 'Choose a unique part from this model.';
    return '';
  }

  function validate(board) {
    if (!fields(board, ['fps','size','shots']) || !Array.isArray(board.shots) ||
        !board.shots.length || board.shots.length > 128) return 'Use a Feta storyboard with 1–128 shots.';
    if (!Number.isInteger(board.fps) || board.fps < 1 || board.fps > 60) return 'Use 1–60 whole fps.';
    if (scene.motion && board.fps !== scene.motion.fps)
      return 'Motion was sampled at ' + scene.motion.fps + ' fps. Keep that frame rate.';
    if (!vector(board.size,2) || board.size.some(n => n < 64 || n > 4096 || n % 2) ||
        board.size[0] * board.size[1] > 4096 * 2160)
      return 'Use even dimensions of 64–4096, up to 4096 × 2160 pixels.';
    let frames = 0;
    for (const [i, shot] of board.shots.entries()) {
      const error = shotError(shot);
      if (error) return 'Shot ' + (i+1) + ' · ' + error;
      frames += shot.frames;
      if (frames > board.fps * 600) return 'Keep the film within ten minutes.';
      const width = fit(board,shot);
      // Linear and smooth zoom both stay between their sampled endpoints.
      for (const zoom of [shot.from[2], key(shot, shot.frames-1)[2]]) {
        const visible = f32(width / zoom);
        if (!Number.isFinite(visible) || visible < 1e-10)
          return 'Shot ' + (i+1) + ' · Cannot frame these bounds. Change the focus or angle.';
      }
    }
    if (new Blob([JSON.stringify(normalize(board))]).size > 262144) return 'Reduce storyboard size to 256 KiB.';
    return '';
  }

  function key(shot, index) {
    // Match the renderer's f32 loop test even for fractional starting angles.
    const {from, to, frames, easing} = shot;
    const span = f32(f32(to[0]) - f32(from[0]));
    const loop = easing === 'linear' && span !== 0 && span % 360 === 0 &&
      f32(from[1]) === f32(to[1]) && f32(from[2]) === f32(to[2]);
    let t = f32(index / Math.max(1, loop ? frames : frames - 1));
    if (easing !== 'linear') t = f32(f32(t*t) * f32(3 - 2*t));
    return from.map((n,i) => {
      const delta = f32(f32(to[i]) - f32(n));
      return f32(f32(n) + f32(delta * t));
    });
  }

  function axes([yaw, pitch]) {
    const rad = f32(Math.PI / 180);
    const y = f32(yaw * rad), p = f32(pitch * rad);
    const sy = Math.sin(y), cy = Math.cos(y), sp = Math.sin(p), cp = Math.cos(p);
    return {right:[cy, 0, -sy], up:[-sy*sp, cp, -cy*sp], toward:[sy*cp, sp, cy*cp]};
  }

  function fit(board, shot) {
    const [x,y,z] = subject(shot).half;
    const radius = ([a,b,c]) => Math.abs(a)*x + Math.abs(b)*y + Math.abs(c)*z;
    const aspect = board.size[0] / board.size[1];
    // A zoom-only shot has the same projected extent at every frame.
    const fixed = shot.from[0] === shot.to[0] && shot.from[1] === shot.to[1];
    const count = fixed ? 1 : shot.frames;
    let width = 0;
    for (let i = 0; i < count; i++) {
      const {right, up} = axes(key(shot,i));
      width = Math.max(width, radius(right), radius(up) * aspect);
    }
    return 2.16 * width;
  }

  function view(board, shot, index, fitWidth, centerOverride) {
    const pose = key(shot,index);
    const {right, up, toward} = axes(pose);
    const width = fitWidth / pose[2];
    const [x,y] = shot.anchor ?? [0.5,0.5];
    const dx = (0.5-x) * width, dy = (y-0.5) * width * board.size[1] / board.size[0];
    const center = centerOverride ?? subject(shot).center;
    const focus = center.map((n,i) => n + dx*right[i] + dy*up[i]);
    return {right, up, toward, focus, width};
  }

  return {normalize, validate, key, fit, view};
}
