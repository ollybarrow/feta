// Index each visible surface once per decoded ID image. A linked list of
// one-based pixel offsets preserves raster order without arrays per pixel.
function makeTracker({data, width, height}, parts) {
  const colors = new Map(), names = new Map();
  const next = new Uint32Array(width * height);
  const colorAt = i => (data[i] << 16) | (data[i + 1] << 8) | data[i + 2];
  for (const part of parts) {
    const surface = {part, first:0, last:0, pixels:0, sx:0, sy:0};
    colors.set(parseInt(part.color.slice(1), 16), surface);
    names.set(part.name, names.has(part.name) ? null : surface);
  }
  let previous = 0, surface;
  for (let y = 0, i = 0; y < height; y++) {
    for (let x = 0; x < width; x++, i++) {
      const color = colorAt(i * 4);
      if (color !== previous) {
        surface = colors.get(color);
        previous = color;
      }
      if (!surface) continue;
      if (surface.last) next[surface.last - 1] = i + 1;
      else surface.first = i + 1;
      surface.last = i + 1;
      surface.sx += x;
      surface.sy += y;
      surface.pixels++;
    }
  }

  function pick(x, y) {
    if (!(x >= 0 && x < width && y >= 0 && y < height)) return null;
    const color = colorAt((Math.floor(y) * width + Math.floor(x)) * 4);
    return colors.get(color)?.part ?? null;
  }

  function highlight(ctx, part) {
    if (!part) return;
    const s = colors.get(parseInt(part.color.slice(1), 16));
    if (!s?.pixels) return;
    ctx.save();
    ctx.fillStyle = 'rgba(255,88,41,0.32)';
    // Merge contiguous pixels into horizontal spans, including thin features.
    for (let i = s.first; i;) {
      let end = i;
      while (end % width !== 0 && next[end - 1] === end + 1) end++;
      ctx.fillRect((i - 1) % width, Math.floor((i - 1) / width), end - i + 1, 1);
      i = next[end - 1];
    }
    ctx.restore();
  }

  // Match inspect/video/callouts/tracking.rs. Keep the best real pixel for
  // each combination of cards that would obscure it, including on hollow parts.
  function candidates(s, slot, boxes) {
    const best = new Array(1 << boxes.length);
    if (!s?.pixels) return best;
    const cx = s.sx / s.pixels, cy = s.sy / s.pixels;
    const [a,b,w,h] = boxes[slot];
    const px = a + Math.floor(w / 2), py = b + Math.floor(h / 2);
    const gap = Math.max(6, Math.floor(Math.min(width, height) / 60));
    for (let i = s.first; i; i = next[i - 1]) {
      const x = (i - 1) % width, y = Math.floor((i - 1) / width);
      let blocked = 0;
      for (let j = 0; j < boxes.length; j++) {
        const rect = boxes[j];
        if (x + gap >= rect[0] && x < rect[0] + rect[2] + gap &&
            y + gap >= rect[1] && y < rect[1] + rect[3] + gap) blocked |= 1 << j;
      }
      if (blocked & (1 << slot)) continue;
      const leader = (x - px) ** 2 + (y - py) ** 2;
      const score = (x - cx) ** 2 + (y - cy) ** 2 + 0.018 * leader;
      if (!best[blocked] || score < best[blocked].score) best[blocked] = {score, x, y};
    }
    return best;
  }

  function bestPin(choices, cards) {
    let best;
    for (let i = 0; i < choices.length; i++) {
      if (i & cards) continue;
      const pin = choices[i];
      if (pin && (!best || pin.score < best.score)) best = pin;
    }
    return best ? [best.x, best.y] : null;
  }

  function locate(active) {
    const n = active.length;
    if (n > 6) throw Error('At most six labels can be active at once.');
    const boxes = active.map(a => a.box);
    const surfaces = active.map(a => names.get(a.part));
    const choices = surfaces.map((s, i) => candidates(s, i, boxes));
    // Up to 64 layouts. Prefer the most visible labels, then earlier cues.
    let targets = new Array(n).fill(null), rank = 0;
    for (let cards = 1; cards < (1 << n); cards++) {
      const pins = new Array(n).fill(null);
      let score = 0;
      for (let i = 0; i < n; i++) {
        if (!(cards & (1 << i))) continue;
        pins[i] = bestPin(choices[i], cards);
        if (!pins[i]) { score = 0; break; }
        score += (1 << n) + (1 << (n - i - 1));
      }
      if (score > rank) { targets = pins; rank = score; }
    }
    return targets.map((target, i) => {
      const pixels = surfaces[i]?.pixels ?? 0;
      return {target, pixels, status:target ? 'visible' : pixels ? 'covered' : 'hidden'};
    });
  }

  return {pick, highlight, locate};
}
