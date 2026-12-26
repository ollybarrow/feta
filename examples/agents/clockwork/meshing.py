"""Check positive gear engagement, including the two directions of lost motion."""
from shapely import affinity, polygons, union_all
from .solids import CY


def footprint(mesh):
    # Union the actual triangulated tooth faces, retaining their installed phase.
    faces = mesh.triangles[mesh.face_normals[:, 2] > .99]
    return union_all(polygons(faces[:, :, :2]))


def engagement(kit):
    gears = {p["name"]: footprint(p["world"]) for p in kit.items
             if p["name"] == "Crown" or p["name"].endswith(" pinion")}
    if len(gears) != 3:
        raise ValueError("Expected two pinions driving the crown")
    gaps = []
    for i in range(25):
        # 9 degrees on the 40T crown is one tooth pitch.
        angle = 9*i/24
        crown = affinity.rotate(gears["Crown"], angle, origin=(60, CY))
        for name, x in [("Rear pinion", 0), ("Front pinion", 120)]:
            def pinion(delta):
                return affinity.rotate(gears[name], -2*angle+delta, origin=(x, 40))

            gaps.append(crown.distance(pinion(0)))
            # A locked crown must obstruct either direction after backlash.
            for sign in [-1, 1]:
                if crown.intersection(pinion(sign)).area < .001:
                    raise ValueError(f"Uncoupled {name} at {angle} degrees")
    if min(gaps) < .12:
        raise ValueError("Insufficient tooth clearance")
    return dict(minFlankGapMm=min(gaps), maxFlankGapMm=max(gaps),
                lockedCrownBlockedAtOneDegree=2*len(gaps))
