# Pippin workshop notes

Read alongside [Mechanical Pippin](mechanical-pippin.md) and the 16-step **Build it** sequence. All dimensions below are millimetres. This is an adult bench prototype with exposed gear teeth, small parts, projecting pins and pinch points. Keep it away from children. Wear eye protection when cutting or finishing stock. Stop if any joint binds.

## Start with the coupon

1. Slice `fit-first.stl` at 100%. With the hex toward the right and the largest hole last, the openings are Ø5.16, a 5.64 wide slot, Ø6.18, Ø6.36, Ø6.60, 8.18 across flats and Ø14.34. Test the actual metal stock. The small round bores and hex allow a thin glue line. The 5 mm pin must slide freely in the slot. The 6 mm rod must turn freely in the 6.36 and 6.60 bores.
2. Print one journal from `parts/` to check the 14 mm barrel turns in the large hole without wobble. Use it in the build or keep as a spare. Check first-layer flare, remove burrs and size tight holes by hand. Tune hole compensation locally before committing to six plates. Scaling the assembly changes the gear centres and stock fits. See Prusa's [fit advice](https://help.prusa3d.com/article/modeling-with-3d-printing-in-mind_164135) and [first-layer guidance](https://help.prusa3d.com/article/elephant-foot-compensation_114487).
3. Print each file in `plates/` once, keeping its orientation. Set millimetres, preserve relative positions and centre on a clear 220 × 220 bed. The individual files in `parts/` are duplicates for replacement or colour changes. Use `parts.csv` and `manifest.json` to identify parts. Mark the printed top of each pinion before removal. Clear the horizontal crosspin bore in the yoke stem with a hand reamer if needed. Support the stem and work from both ends.
4. Tested in PrusaSlicer 2.9.2 with PLA, 0.4 nozzle, 0.20 layers, 4 perimeters, 5 solid layers top and bottom, 30% gyroid, 2 mm outer brim, no supports or skirt. Remove the brim, especially around tooth roots. Check the bed has no clip, purge line or excluded zone in the footprints. Estimates for six plates total about 599 g and 50 h 18 min, plus 10 g and 62 min for the coupon. Review your own machine's layer preview and limits. No physical print test yet.

## Stock and tools

| Quantity | Stock | Use |
| ---: | --- | --- |
| 2 | 8 across flats hex bar × 76 | Rolling axles |
| 2 each | Ø6 smooth rod × 100, × 50 and × 68 | Hips, locators and wing spindles respectively |
| 1 | Ø6 smooth rod × 19.6 | Fixed centre arbor |
| 5 | Ø5 smooth rod × 22 | Four crank pins and one eccentric |
| 1 | Ø5 smooth rod × 46 | Yoke crosspin |
| 4 | Silicone O-ring, 72 ID × 3 section | Tyres on Ø74 seats |

Use straight, smooth metal stock. Chamfer sharp ends and polish running surfaces. Have callipers, square, fine files, shims, clamps and a slow-setting adhesive compatible with the print and metal. Test the bond on scraps, key only the bonded areas and follow the adhesive's ventilation and cure instructions. Paint decorative marks on the blanks, keeping paint off mating surfaces.

## Dry-fit the entire mechanism before bonding

Orient the nose to the right as in the guide. Near means the side facing you. Use the centre of the rear axle as horizontal zero and the axle line as height zero. The front axle is 120 to the right. Keep the 6 thick rails parallel, inside gap 38 and overall width 50. Dry-assemble in the order shown, check timing, then repeat in stages to secure each subassembly. Remove temporary shims. Keep adhesive out of all moving fits.

- **Steps 1–2.** Centre the keel 60 forward and 25 below the axle line. Fix its ends to the rails during frame closure. The hips project 25 outside each rail. The locators finish flush. Bond the hips and locators to the rails. Fix the short arbor in the far rail with its far end flush. Bond the 3.6 thick thrust ring against the inside of that rail.
- **Steps 3–5.** Set each hex bar to project 13 beyond each outer rail. The 18 diameter journal flanges face inwards. Fix both journals and the pinion to each shaft. Measure from the far end of the bar. Far journal spans 12.6–23, pinion 23–31 and near journal 53–63.4. Fit the near journals in step 8. Leave both barrels free in the rails. At home each hex has horizontal top and bottom flats. The large timing hole of each pinion and the crown eccentric point right. The small dots sit above the timing hole. Rear has one, front two. Bond the eccentric into the crown flush on the far face. Leave the crown free on the arbor. Bond only the thin keeper to the tip with 0.4 clearance either side of the gear. Turn through two full axle revolutions by hand and reset the marks.
- **Steps 6–8.** Put the guide over the stem before inserting the crosspin. Seat the eccentric in the horizontal slot. Centre the guide 60 forward, bottom 80 above axle height and flush with both inner rail faces. Fix the guide to the rails with the stem square and sliding freely. Each head or tail stack is a 13 packer, 12 blank and 13 packer on its two rods. Keep both stacks clear of the slide. Close the near rail after fitting its journals. At home the eccentric sits to the right at mid-stroke.
- **Steps 9–11.** Bond the 46 crosspin in the stem only. Set each lever slot over the pin before installing the saddles. Stand the saddles on the rail tops with their centres 30 and 90 forward. Their 68 long hinge rods finish flush. From tail toward nose the near stack is short spacer (5.4), lever (10), long spacer (35.4). Reverse this for the far stack. Distribute 1.2 total axial play per stack. Fix the saddle feet to the rails and spindle ends to the saddles. Check that both levers pivot and the crosspin slides in both slots.
- **Steps 12–14.** Seat the four rings evenly. Bond each crank flush to the inside wheel face, projecting 10 outward. At home the near rear crank points right, near front left. Reverse both on the far side. Bond the wheels to the hex ends, flush outside with a 1 gap to the rail. Slip each 14.5 sleeve over its hip followed by a 6 leg, toe forward and crank in slot. Bond only the 3.5 cap to the rod end, flush. Leave 1 total side play for each leg.
- **Steps 15–16.** Match the two different wing mortises to the tabs with the tips trailing. Bond flat to the lever seats. Let all joints cure. With the frame supported, turn a wheel slowly forward and back. Check that every pin remains engaged and that the teeth run freely. Test on a flat, hard surface by pushing the frame gently. If the tyres skid, check drag, shaft parallelism, tooth alignment, ring seating and glue contamination before applying more force.
