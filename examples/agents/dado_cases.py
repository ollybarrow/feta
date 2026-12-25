"""Through dado fixtures, the original two polygon profiles and independent drawings."""

from dataclasses import dataclass


@dataclass
class Case:
    scene: dict
    targets: list
    inserts: list
    instruction: str
    point: list
    profiles: list
    checks: list

    def rules(self):
        return dict(anchor="Back", directions={s: ["+z"] for s in self.inserts},
                    before=[[s, t] for s in self.inserts for t in self.targets])


def box(name, color, x, y, z, a, b, c):
    return dict(name=name, color=color, shape=dict(type="box", size=[a, b, c], center=[x, y, z]))


def xy(normal, station, vertical):
    return [station, normal] if vertical else [normal, station]


def profile(name, sign, outside, inside, floor, length, span, slots, vertical=False):
    # Original drawing in world mm. Replay the original literal vertices
    # unchanged for --control, update both panels for --redraw.
    points = [[outside, 0], [inside, 0]]
    for start, end in slots:
        points.extend([[inside, start], [floor, start], [floor, end], [inside, end]])
    points.extend([[inside, length], [outside, length]])
    polygon = [xy(sign * x, y, vertical) for x, y in points]
    args = dict(name=name, distance_mm=span, origin_mm=[0, 0, -span / 2],
                profile=dict(type="polygon", points_mm=polygon))
    return dict(op="extrude_profile", replace=True, args=args)


def drawing(name, sign, inside, floor, span, slots, vertical=False):
    # A 5 × 13 grid inside each of three nominal faces, independent of the
    # generated mesh, the fitting tool's own samples and the control recipe.
    points = []
    for start, end in slots:
        for i in range(5):
            t = (i + 0.5) / 5
            x = sign * (inside + t * (floor - inside))
            y = start + t * (end - start)
            for j in range(13):
                z = span * (j - 6) / 13
                for u, v in ((x, start), (x, end), (sign * floor, y)):
                    points.append([*xy(u, v, vertical), z])
    return dict(name=name, unit="mm", tolerance=0.05, points=points)


def bookcase(raised, redraw=False):
    dy = 37 if raised else 0
    cut_dy = dy if redraw else 0
    width, height = 1219.2, 711.2
    targets = ["Side L", "Side R"]
    inserts = ["Lower shelf", "Upper shelf"]
    parts = [box("Back", "#4C6A6A", 0, height / 2, -154, width, height, 8)]
    profiles, checks = [], []
    for sign, name in zip((-1, 1), targets):
        parts.append(box(name, "#986446", sign * 600.6, height / 2, 0, 18, height, 300))
        profiles.append(profile(name, sign, 609.6, 591.6, 597.8, height, 300,
                                [(220.8 + cut_dy, 239.2 + cut_dy), (459.8, 478.2)]))
        checks.append(drawing(name, sign, 591.6, 597.8, 300,
                              [(220.8 + dy, 239.2 + dy), (459.8, 478.2)]))
    for name, y in [("Base", 9), ("Top", height - 9)]:
        parts.append(box(name, "#4C6A6A", 0, y, 0, width - 36, 18, 300))
    for name, y in zip(inserts, (230 + dy, 469)):
        parts.append(box(name, "#C48C53", 0, y, 0, width - 24, 18, 300))
    scene = dict(name="Birch bookcase", version=1, unit="mm", parts=parts)
    intent = ("Cut matching through dados in both sides for these shelves with 0.2 mm clearance "
              "on both cheeks and at the bottom. Keep the shelves and case fixed.")
    return Case(scene, targets, inserts, intent, [-0.6006, 0.3, 0.15], profiles, checks)


def dividers(shifted, redraw=False):
    dx = 32 if shifted else 0
    cut_dx = dx if redraw else 0
    targets = ["Base", "Top"]
    inserts = ["Divider A", "Divider B", "Divider C"]
    parts = [box("Back", "#3D525D", 240, 0, -114, 480, 256, 8)]
    profiles, checks = [], []
    for sign, name in zip((-1, 1), targets):
        parts.append(box(name, "#BA835B", 240, sign * 120, 0, 480, 16, 220))
        profiles.append(profile(name, sign, 128, 112, 117.2, 480, 220,
                                [(95.3, 104.7), (228.8 + cut_dx, 241.2 + cut_dx), (382.3, 397.7)], vertical=True))
        checks.append(drawing(name, sign, 112, 117.2, 220,
                              [(95.3, 104.7), (228.8 + dx, 241.2 + dx), (382.3, 397.7)], vertical=True))
    for name, x, thickness in zip(inserts, (100, 235 + dx, 390), (9, 12, 15)):
        parts.append(box(name, "#65948F", x, 0, 0, thickness, 234, 220))
    scene = dict(name="Record rack", version=1, unit="mm", parts=parts)
    intent = ("Slot the base and top for all three dividers. Allow 0.2 mm on each side and at "
              "the floor of each slot. Leave the back and dividers in place.")
    return Case(scene, targets, inserts, intent, [0.24, -0.12, 0.11], profiles, checks)


def guide(scene, cuts, removal):
    """Use the reviewed stock, the engine's cut report and the checked slide order."""
    if not removal["pass"] or scene["unit"] != "mm":
        raise ValueError("Missing slide plan or unexpected units")
    rows = [f'# {scene["name"]} · Dry fit', '', '## Panel blanks', '',
            'Nominal case dimensions in mm. Allow extra stock for saw cuts and trimming.', '',
            '| Part | Width | Height | Depth |', '| --- | ---: | ---: | ---: |']
    for p in scene["parts"]:
        x, y, z = p["shape"]["size"]
        rows.append(f'| {p["name"]} | {x:g} | {y:g} | {z:g} |')
    rows += ['', '## Full-length grooves', '',
             'Viewed from the front. Measure from the bottom of a side panel or the left end '
             'of a horizontal panel. All grooves run front to back. Dimensions in mm rounded '
             'to 0.01. Test the fit on scrap before cutting the panels.', '',
             '| Panel | Face | Insert | Start | Width | Depth | Stock left behind |',
             '| --- | --- | --- | ---: | ---: | ---: | ---: |']
    faces = {"+x": "Right", "-x": "Left", "+y": "Top", "-y": "Bottom"}
    for c in cuts:
        rows.append(f'| {c["part"]} | {faces[c["face"]]} | {c["fromPart"]} | {c["startMm"]:.2f} '
                    f'| {c["widthMm"]:.2f} | {c["depthMm"]:.2f} | {c["remainingMm"]:.2f} |')
    rows += ['', '## Trial assembly', '',
             'Support every panel throughout. Feta checked straight paths only. '
             'Fasteners, loads, tooling and tip resistance need separate review.', '',
             f'1. Hold {removal["anchor"]} fixed.']
    approach = {"+x": "right", "-x": "left", "+y": "top", "-y": "bottom",
                "+z": "front", "-z": "rear"}
    for i, step in enumerate(reversed(removal["steps"]), 2):
        rows.append(f'{i}. Slide {step["part"]} into position from the {approach[step["direction"]]}.')
    return '\n'.join(rows) + '\n'
