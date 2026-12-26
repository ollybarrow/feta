"""One order and one inventory for the moving assembly guide and the print kit."""
from collections import defaultdict
import csv
from shapely import box
from .solids import profile, disk, hexagon, bar
from .plates import save


def instructions(kit):
    left = {p["name"]: p for p in kit.items}
    steps = []

    def stage(title, text, *names, offset=None):
        parts = []
        for name in names:
            p = left.pop(name)
            approach = {"Near lever": (-20, 0, 0), "Far lever": (17, 0, 0),
                        "Near spindle": (-105, 0, 0), "Far spindle": (-105, 0, 0)}
            parts.append(dict(name=name, offset=offset or approach.get(name, p["offset"]), hide=p["hide"]))
        steps.append(dict(title=title, text=text, parts=parts))

    def take(step, suffix=""):
        return [name for name, p in left.items() if p["step"] == step and name.endswith(suffix)]

    stage("Set up the far rail",
          "Face the nose right. The solid centre web goes at the back. Dry-fit the keel between "
          "the rails, centred on the lower tie.",
          "Far rail", "Keel")
    stage("Locate the fixed pins",
          "Centre both 100 mm hip rods in the upper holes. Seat the 50 mm locators and 19.6 mm "
          "arbor flush at the back. Fit the thick thrust ring against the rail.",
          *take(1))
    stage("Index both pinions",
          "Slide the far journals into the rail with flanges inside. On each hex bar point the "
          "large timing hole right. Small dots go above it. One dot at the tail, two at the nose.",
          *take(2, "shaft"), *take(2, "journal"), *take(2, "pinion"))
    stage("Mesh the 40-tooth gear",
          "Set the offset 5 × 22 pin flush at the back of the crown and pointing toward you. "
          "Index it to the right. Slip the gear onto the arbor and test both pinions.",
          "Crown", "Eccentric")
    stage("Capture the crown",
          "Bond the thin keeper flush to the tip of the fixed arbor. Preserve 0.4 mm at each "
          "gear face. Spin two axle turns for one full crown turn, then return to the marks.",
          "Cam keeper")
    stage("Fit the sliding yoke",
          "Slip the guide over the stem first. Slide them in together so the eccentric enters "
          "the long horizontal slot. Set the bottom of the guide 80 mm above axle height.",
          "Lift", "Slide guide")
    stage("Sandwich the head and tail",
          "Put a 13 mm packer on each pair of rods. Fit the head at the front and tail at "
          "the rear, then the two remaining packers. Face the muzzle right.",
          "Far Rear packer", "Far Front packer",
          "Tail", "Head", "Near Rear packer", "Near Front packer")
    stage("Close the frame",
          "Fit the near journals with flanges inside. Keep 38 mm between rails. Check free "
          "motion and the full 24 mm lift before fixing the stationary frame joints.",
          *take(5, "journal"), "Near rail")
    stage("Centre the follower pin",
          "Insert the 5 × 46 crosspin from the tail. With the gear marks reset, it sits "
          "125 mm above the wheel centres. Leave 17 mm projecting on each side of the stem.",
          "Crosspin", offset=(-90, 0, 0))
    stage("Engage the wing levers",
          "Slide the near lever onto the tail end of the crosspin, the far lever onto the "
          "nose end. Place each short spacer toward its nearest saddle and the long spacer opposite.",
          *take(8, "lever"), *take(8, "spacer"))
    stage("Pin the hinges",
          "Set the saddles on the rail tops. Thread each 6 × 68 spindle through both saddles, "
          "the spacers and its lever. Bond only the feet and shaft ends. Test the flap.",
          *take(6), *take(8, "spindle"))
    stage("Time all four wheels",
          "Fit the rings and 5 × 22 crank pins. With the timing marks right, both near pins "
          "point inward toward each other. Both far pins point away. Leave 1 mm to each rail.",
          *take(7))
    stage("Hang the slotted legs",
          "Slide a long hip sleeve onto each rod, then fit each leg over its hip and wheel "
          "pin together. The toes point to the nose. Check each pin stays in its slot.",
          *take(10, "sleeve"), *[n for n in take(10) if not n.endswith("sleeve")])
    stage("Retain the hips",
          "Bond only the four caps to the stationary hip rods, flush with their ends. Give "
          "each leg 1 mm total side play. Keep adhesive clear of every pivot.", *take(11))
    stage("Seat the feathers",
          "Match the wing mortises to the raised tabs, feather tips trailing. Bond the flat "
          "seats to the arms. Roll slowly in both directions and check both tips clear the head.",
          *take(9))
    stage("Finish and test",
          "Paint the details on the solid blanks. Once cured, roll on a flat surface. Two "
          "wheel turns give two strides per leg and one complete flap. Stop if anything binds.",
          *take(4))
    if left:
        raise ValueError(f"Unassigned parts {list(left)}")
    return steps


def hardware(kit, out):
    rods = defaultdict(list)
    for p in kit.items:
        if p["note"]:
            rods[p["note"]].append(p["name"])
    with (out/"hardware.csv").open("x", newline="", encoding="utf-8") as stream:
        writer = csv.writer(stream)
        writer.writerow(["Count", "Stock (mm)", "Locations"])
        for note, names in rods.items():
            writer.writerow([len(names), note, ", ".join(names)])
    # The smaller left end has the 5 mm bonded fit. Keep this off production beds.
    sample = box(0, 0, 91, 24)-disk(8, 12, 2.58)-bar((19, 8), (19, 16), 2.82)
    for x, r in [(30, 3.09), (41, 3.18), (52, 3.3), (79, 7.17)]:
        sample -= disk(x, 12, r)
    save(out/"fit-first.stl", [profile(sample-hexagon(64, 12), 6)])
