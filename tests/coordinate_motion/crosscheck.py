"""Check small schedules against exhaustive joint steps and exact cube gaps."""

from collections import Counter, deque
from fractions import Fraction
from functools import lru_cache
from itertools import combinations, product
import json
import os
import random
import subprocess
import sys


# Grid points are multiples of 12 units. Dividing any leg into 1..4 ticks
# therefore gives integer coordinates throughout, including the final tick.
SCALE = 48
GRID = list(product(range(-24, 25, 12), repeat=3))
SIDE_MM, GAP_MM = 137, 17


def sub(a, b):
    return tuple(x - y for x, y in zip(a, b))


@lru_cache(maxsize=None)
def clear(u, v):
    # Relative cube centres must stay separated along at least one axis.
    # The maximum of six signed linear functions is piecewise linear.
    # Its minimum occurs at an endpoint or where two of the lines meet.
    lines = [(s * d, s * x) for s in (1, -1) for d, x in zip(sub(v, u), u)]
    times = {Fraction(0), Fraction(1)}
    for (a, b), (c, d) in combinations(lines, 2):
        if a != c:
            t = Fraction(d - b, a - c)
            if 0 < t < 1:
                times.add(t)
    closest = min(max(a * t + b for a, b in lines) for t in times) / SCALE
    limit = Fraction(SIDE_MM + GAP_MM, 1000)
    # Keep fixtures outside the planner's numerical guard band.
    assert abs(closest - limit) > Fraction(1, 100_000)
    return closest > limit


def oracle(paths):
    start = (0,) * len(paths)
    target = tuple(len(p) - 1 for p in paths)

    def conflicts(prev, nxt):
        for i, j in combinations(range(len(paths)), 2):
            a, b = paths[i], paths[j]
            if not clear(sub(a[prev[i]], b[prev[j]]), sub(a[nxt[i]], b[nxt[j]])):
                yield i, j

    queue = deque([(start, 0)])
    seen = {start}
    while queue:
        pos, tick = queue.popleft()
        if pos == target:
            return tick, conflicts
        choices = [(u, u + 1) if u < v else (u,) for u, v in zip(pos, target)]
        for step in product(*choices):
            if step in seen or any(conflicts(pos, step)):
                continue
            seen.add(step)
            queue.append((step, tick + 1))
    return None, conflicts


def cases(n, rng):
    for trial in range(32):
        ticks = trial % 4 + 1
        if trial < 4:
            yield [((i * 12, 12, 0), [((i * 12, 24, 24), ticks)]) for i in range(n)]
        elif trial < 12:
            starts = [(-24, 0, 0), (0, -24, 0), (0, 0, -24), (-24, -24, -24)][:n]
            yield [(p, [(tuple(-x for x in p), ticks)]) for p in starts]
        elif trial < 16:
            starts = rng.sample(GRID, n)
            yield [(p, [(starts[1 - i] if i < 2 else (-36, 0, 12 * i), ticks)])
                   for i, p in enumerate(starts)]
        else:
            coords = rng.sample(GRID, 2 * n)
            sample = []
            for a, b in zip(coords[:n], coords[n:]):
                t = rng.randint(1, 4)
                stops = [(b, t)]
                if t >= 2 and rng.random() < .78:
                    near = [(0, 0, 0), (0, 0, 12), (0, 12, 0)]
                    middle = rng.choice([v for v in near if v not in (a, b)])
                    k = rng.randint(1, t - 1)
                    stops = [(middle, k), (b, t - k)]
                sample.append((a, stops))
            yield sample


def verify_pose(clip, names, paths, steps, fps):
    joints = {j["id"]: j for j in clip["joints"]}
    assert abs(clip["duration"] - (len(steps) - 1) / fps) < 1e-10
    for i, name in enumerate(names):
        joint, = [j for j in joints.values() if "part:" + name in j["parts"]]
        for index in range(len(steps) * 2 - 1):
            time = index / (2 * fps)
            progress = [steps[index // 2][i], steps[(index + 1) // 2][i]]
            expected = [sum(paths[i][k][a] for k in progress) / (2 * SCALE) for a in range(3)]
            actual = [v / SCALE for v in paths[i][0]]
            current = joint
            while current:
                assert current["kind"] == "slider"
                keys = current["keys"]
                for (u, x), (v, y) in zip(keys, keys[1:]):
                    if u <= time <= v:
                        shift = x + (y - x) * (time - u) / (v - u)
                        actual = [a + shift * b for a, b in zip(actual, current["axis"])]
                        break
                else:
                    raise AssertionError((time, keys))
                current = joints.get(current.get("parent"))
            assert max(map(abs, sub(expected, actual))) < 1e-9, (actual, expected, time)


def verify(spec, fps, call):
    parts, paths, requests = [], [], []
    names = [f"Block{i}" for i in range(len(spec))]
    for name, (start, stops) in zip(names, spec):
        shape = dict(type="box", center=[x / SCALE for x in start], size=[SIDE_MM / 1000] * 3)
        parts.append(dict(name=name, shape=shape))
        path, waypoints = [start], []
        for end, frames in stops:
            src = path[-1]
            path.extend(tuple(x + (y - x) * k // frames for x, y in zip(src, end))
                        for k in range(1, frames + 1))
            waypoints.append(dict(offset=[x / SCALE for x in sub(end, start)], frames=frames))
        paths.append(path)
        requests.append(dict(id=name, parts=[name], waypoints=waypoints))
    expected, hits = oracle(paths)
    rev = call("load", scene=dict(version=1, name="Sweep", parts=parts))["result"]["revision"]
    request = dict(clearance=GAP_MM / 1000, payloads=requests, fps=fps)
    answer = call("coordinate_motion", request=request, ifRevision=rev)
    assert answer["ok"] == (expected is not None), (expected, answer)
    if expected is None:
        assert "no schedule" in str(answer), answer
        return "blocked"
    result = answer["result"]
    assert rev == result["revision"]
    schedule = result["schedule"]
    steps = schedule["progress"]
    assert schedule["frames"] == expected == len(steps) - 1
    assert steps[0] == [0] * len(spec) and steps[-1] == [len(v) - 1 for v in paths]
    for a, b in zip(steps, steps[1:]):
        assert a != b and all(i in (0, 1) for i in sub(b, a)) and not any(hits(a, b))
    direct = [[min(t, len(v) - 1) for v in paths] for t in range(expected + 1)]
    predicted = {(names[i], names[j]) for a, b in zip(direct, direct[1:]) for i, j in hits(a, b)}
    assert {(v["a"], v["b"]) for v in schedule["baselineConflicts"]} == predicted
    verify_pose(result["baseline"], names, paths, direct, fps)
    verify_pose(result["motion"], names, paths, steps, fps)
    sim = call("simulate_motion", plan=result["motion"], ifRevision=rev)
    assert sim["result"]["report"]["pass"], sim
    return "wait" if predicted else "direct"


if __name__ == "__main__":
    rng = random.Random(230413)
    counts = Counter()
    with subprocess.Popen([sys.argv[1], "serve"], env={**os.environ, "FETA_UPDATE_CHECK": "0"},
                          text=True, stdin=subprocess.PIPE, stdout=subprocess.PIPE) as cli:
        def call(op, **args):
            cli.stdin.write(json.dumps(dict(op=op, args=args)) + "\n")
            cli.stdin.flush()
            return json.loads(cli.stdout.readline())

        for n in (2, 3, 4):
            for trial, spec in enumerate(cases(n, rng)):
                try:
                    counts[verify(spec, rng.choice([1, 3, 7, 30]), call)] += 1
                except Exception:
                    print("Failed trial", n, trial, spec)
                    raise
        cli.stdin.close()
        assert cli.wait() == 0
    print("Verified", sum(counts.values()), "schedules", dict(counts))
