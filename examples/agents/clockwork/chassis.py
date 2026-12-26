"""Two flat bearing rails, spacers and pendulum legs riding on wheel crank pins."""
from math import atan2
from shapely import Polygon, box, unary_union, affinity
from pegasus.portrait import portrait
from .solids import (CY, HIP, THROW, GOLD, RED, CREAM, TEAL, RUBY, DARK,
                     disk, bar, locate, tilt, profile)


def rails(kit):
    # The lower tie clears the cam teeth. Each rail keys both hip stations.
    outline = unary_union([
        box(-10, 85, 130, 120), box(12, 116, 108, 132), box(42, 10, 78, 20),
        *(bar((x, 40), (x, 111), 12) for x in (0, 120)),
        bar((0, 40), (47, 16), 6), bar((120, 40), (73, 16), 6)
    ])
    outline = outline.difference(bar((17, 86), (103, 86), 20))
    # Leave enough material above the window for the guide shoe.
    for x in (0, 120):
        outline = outline.union(bar((x, 40), (x, 111), 12))
        outline = outline-disk(x, 40, 7.17)-disk(x, HIP, 3.09)-disk(x, 90, 3.09)
    far = outline.union(bar((60, 15), (60, 123), 10))-disk(60, CY, 3.08)
    kit.xy("Far rail", CREAM, far, -22, 6, 1, hide=True, offset=(0, 0, -120))
    kit.xy("Near rail", CREAM, outline, 22, 6, 5, hide=True)
    kit.add("Keel", TEAL, profile(box(45, -19, 75, 19), 8),
            locate((0, 11, 0), y=(0, 0, -1)), 1, hide=True)
    for label, x in [("Rear", 0), ("Front", 120)]:
        kit.pin(label+" hip", 6, (x, HIP, -50), 100, 1)
        kit.pin(label+" locator", 6, (x, 90, -25), 50, 1)
        for side, k in [("Near", 1), ("Far", -1)]:
            offset = (0, 0, k*70)
            foot = bar((x, 90), (x, HIP), 7)-disk(x, 90, 3.2)-disk(x, HIP, 3.2)
            kit.xy(side+" "+label+" packer", TEAL, foot, k*12.5, 13, 4, hide=True, offset=offset)


def mount(kit):
    # Reuse Pippin's drawn outlines. Make the face and plume one solid each.
    shapes = {p["name"]: p["shape"] for p in portrait()}

    def path(name):
        return Polygon(shapes[name]["profile"]["points"])

    tail = (path("Tail") | bar((0, 90), (0, 121), 9) | bar((-18, 120), (0, 121), 8))
    head = unary_union([path("Head and neck"), path("Mane"), path("Near ear"), path("Near forelock"),
                        bar((120, 90), (120, 123), 10), bar((120, 115), (142, 129), 10),
                        Polygon([(162, 190), (182, 186), (199, 237), (192, 240)]), disk(195.5, 238.5, 3.81)])
    head = (head & box(97, 70, 220, 252)).buffer(.6).buffer(-.6)
    for name, x, poly, color in [("Tail", 0, tail, RUBY), ("Head", 120, head, CREAM)]:
        poly = poly-disk(x, HIP, 3.18)-disk(x, 90, 3.18)
        kit.xy(name, color, poly, 0, 12, 4, hide=True)

    # The coloured markings represent paint, not extra, loose print parts.
    regions = [("Flame", path("Near tail flame"), "#ff8959", tail),
               ("Mane", path("Mane") | path("Near mane lock"), RED, head),
               ("Lock", path("Near forelock"), RUBY, head),
               ("Ear", path("Near inner ear"), "#f48e72", head),
               ("Cheek", path("Near blush"), "#ffa582", head),
               ("Eye", disk(165, 176, 5.6), DARK, head),
               ("Spark", disk(166, 178, 1.6), "#ffffff", head),
               ("Nose", path("Near muzzle"), "#ffce99", head),
               ("Smile", path("Near smile"), DARK, head),
               ("Nostril", path("Near nostril"), DARK, head),
               ("Horn", Polygon([(164, 194), (182, 188), (205, 249), (186, 247)]), GOLD, head),
               ("Rein", path("Near neck ribbon"), TEAL, head),
               ("Charm", disk(139, 138, 6), GOLD, head)]
    for side, k in [("Near", 1), ("Far", -1)]:
        for i, (name, mask, color, blank) in enumerate(regions):
            paint = (mask & blank.buffer(-.1)).simplify(.07)
            if paint.geom_type != "Polygon":
                paint = max(paint.geoms, key=lambda p: p.area)
            kit.xy(side+" "+name, color, paint, k*(6.04+.018*i), .06, 4, stock=True, hide=True)


def legs(kit):
    for label, x, phase in [("Rear", 0, 1), ("Front", 120, -1)]:
        for side, k in [("Near", 1), ("Far", -1)]:
            prefix = side+" "+label
            off = (0, 0, k*100)
            base = bar((0, HIP), (0, 92), 14) | bar((0, 90), (0, 15), 9)
            hoof = Polygon([(-10, 5), (15, 5), (8, 18), (-9, 18)]).buffer(1)
            base = (base | hoof)-disk(0, HIP, 3.3)-bar((0, 40-THROW-.6), (0, 40+THROW+.6), 2.82)
            rot = tilt(atan2(phase*k*THROW, HIP-40), (0, 0, 1), (x, HIP, 0))
            leg = prefix+" leg"
            kit.add(leg, CREAM, profile(base, 6), rot@locate((x, 0, k*43-3)), 10,
                    joint=leg, offset=off, hide=True)
            kit.add(prefix+" boot", DARK, profile(hoof, .08), rot@locate((x, 0, k*46.04-.04)),
                    10, stock=True, joint=leg, offset=off, hide=True)
            kit.xy(prefix+" sleeve", GOLD, disk(x, HIP, 6.5)-disk(x, HIP, 3.2),
                   k*32.25, 14.5, 10, offset=off)
            kit.xy(prefix+" cap", TEAL, disk(x, HIP, 8)-disk(x, HIP, 3.08),
                   k*48.25, 3.5, 11, offset=off)
