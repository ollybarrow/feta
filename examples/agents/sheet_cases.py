"""Dimensioned panel drawings and original assemblies for the cut sheet example."""

from display_case import rect, style


def plate(name, origin, size, depth=3, plane="xy", holes=(), radius=0):
    args = dict(name=name, plane=plane, origin_mm=origin, distance_mm=depth,
                profile=rect(*size, radius), holes=holes)
    return dict(op="extrude_profile", args=args)


def display():
    # The back is still blank. Four posts define the future mounting pattern.
    vents = [dict(type="slot", center_mm=[x, 0], length_mm=19, width_mm=3, angle_deg=90)
             for x in range(-40, 41, 10)]
    steps = [
        plate("Back", [0, 0, 0], [160, 90]),
        plate("Bezel", [0, 0, 36], [160, 90], holes=[rect(130, 48, 6)]),
        plate("Top", [0, 42, 19.5], [160, 33], plane="xz", holes=vents),
        plate("Bottom", [0, -45, 19.5], [160, 33], plane="xz"),
        plate("Left", [-80, 0, 19.5], [84, 33], plane="yz"),
        plate("Right", [77, 0, 19.5], [84, 33], plane="yz", holes=[rect(15, 8, 2, -20, -3)]),
        plate("Controller", [0, 0, 33], [142, 56], depth=3, radius=6),
    ]
    posts = [f"Post {i}" for i in range(1, 5)]
    centers = [[-67, -34], [67, -34], [67, 34], [-67, 34]]
    for name, (x, y) in zip(posts, centers):
        args = dict(name=name, origin_mm=[x, y, 3], axis=[0, 0, 1],
                    profile_mm=[[0, 2.2], [0, 5], [33, 5], [33, 2.2]])
        steps.append(dict(op="revolve_profile", args=args))
    heights = [8, 13, 24, 15, 32, 21, 28, 35, 24, 17, 22, 10]
    bars = [f"LED {i+1}" for i in range(len(heights))]
    for i, (name, h) in enumerate(zip(bars, heights)):
        steps.append(plate(name, [10*i - 55, h/2 - 17, 36], [7, h], depth=1.5, radius=2))
    steps.extend([style(["Bezel"], "#F2EBDD", 0.2),
                  style(["Top", "Bottom", "Left", "Right", "Back"], "#344558", 0.25),
                  style(["Controller"], "#0C1926", 0.1),
                  style(posts, "#AEAEB3", 0.8),
                  style(bars[:5], "#37E2BF", 0.1), style(bars[5:8], "#A3EAA1", 0.1),
                  style(bars[8:], "#FFA547", 0.1)])
    intent = ("Match this back to all four posts with 0.2 mm extra radius. Keep everything "
              "else fixed and lay out all six case panels on one 360 × 180 mm sheet.")
    drawing = dict(zMm=[0, 3], diameterMm=4.8, centersMm=centers)
    # Each panel lists plane, width, height, cutout count and round holes for the grid
    # planner. None denotes a profile that a rectangle with round holes cannot describe.
    panels = {
        "Back": ("xy", 160, 90, 4, [[x+80, y+45, 4.8] for x, y in centers]),
        "Bezel": ("xy", 160, 90, 1, None),
        "Top": ("xz", 160, 33, 9, None),
        "Bottom": ("xz", 160, 33, 0, []),
        "Left": ("yz", 84, 33, 0, []),
        "Right": ("yz", 84, 33, 1, None),
    }
    return dict(name="Pulse display", steps=steps, target="Back", sources=posts,
                intent=intent, drawing=drawing, panels=panels, sheet=[360, 180], thickness=3)


def rail():
    def holes(xs):
        return [dict(type="circle", center_mm=p, radius_mm=3) for p in xs]

    steps = [
        plate("Backing", [0, 0, -8], [440, 80], depth=8, radius=6),
        plate("Left rail", [-110, 0, 0], [206, 68], depth=8, holes=holes([[-84, -24], [-22, 19]])),
        plate("Right rail", [110, 0, 8], [206, 68], depth=-8, holes=holes([[-98, -13], [76, 22]])),
    ]
    intent = ("Match this backing to both rails with 0.2 mm extra radius. Keep the rails "
              "fixed and lay out all three parts on one 180 × 470 mm sheet.")
    drawing = dict(zMm=[-8, 0], diameterMm=6.4,
                   centersMm=[[-194, -24], [-132, 19], [12, -13], [186, 22]])
    panels = {
        "Backing": ("xy", 440, 80, 4, None),
        "Left rail": ("xy", 206, 68, 2, [[19, 10, 6], [81, 53, 6]]),
        "Right rail": ("xy", 206, 68, 2, [[5, 21, 6], [179, 56, 6]]),
    }
    return dict(name="Offset rails", steps=steps, target="Backing", sources=["Left rail", "Right rail"],
                intent=intent, drawing=drawing, panels=panels, sheet=[180, 470], thickness=8)
