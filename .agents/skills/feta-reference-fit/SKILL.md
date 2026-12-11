---
name: feta-reference-fit
description: Fit a Feta model to reference images and verify silhouette and landmark changes in matched side and front views. Use for likeness corrections, dimensional profile work, or surface features that must wrap across a curved body.
---

# Fit a Feta model to a reference

Work from the editable scene and an export of the previous revision. Use the user's image to identify which outlines and features define the likeness.

## Register the views

- Record each image's pixel dimensions, the origin pixel, its model position, the horizontal model axis and its sign. Feta uses metres and +Y up. For a side showing increasing station to the right, with scale `k` pixels per metre, use `station = s0 + (u-u0)/k` and `height = y0 - (v-v0)/k`. In a front elevation, the horizontal coordinate usually measures width. State which side is visible.
- Solve scale from two identified points with known separation. Check a third landmark. Keep the reference crop, camera roll, projection and scale fixed across revisions. A perspective photograph needs a camera fit before it supports image-space comparisons. Describe its dimensional accuracy in terms of the calibration evidence.
- Mark the primary upper and lower contours at common stations, then mark corners, sill lines, seams or attachment points independently. Identify accessories that interrupt a contour. Keep their measurements separate. Give soft edges a pixel uncertainty appropriate to the image resolution.

## Check the rest of the assembly

A close-up supports local fitting. For other dimensions, distinguish observed proportions, public specifications and design assumptions in each check’s `basis`. When looking up a distance, verify its endpoints on the drawing. Outer edges, centerlines and the midpoint of a group can give different values. Use `center_span` for distances between extreme part centers and `span` for outside extents. For a standing subject, measure `min` along Y against the floor for every support. Inspect the underside sheet and check attachment points at an oblique angle. The [dolly example](../../../examples/cart-measurements.json) shows the check format.

## Build the shape and its surface features

- In a side elevation, the halfway point between the upper and lower edges gives a starting center height. Half their separation gives a starting vertical radius. A front view constrains section widths. Where width is unseen, use another reference or retain an explicit assumption.
- Put loft stations where curvature, cross-section or construction changes. Feta transports each elliptical ring in a plane perpendicular to its path. A sloping centerline can move the projected outline away from the station that generated it. Reproject the **exported mesh**, sample its contours again, and adjust the contributing rings.
- For an inset, painted boundary or window on a compound curve, project its image polygon onto the visible triangulated surface. A side ray locates the near face. Clip the boundary at triangle edges and interpolate each point on its actual face. Use matched surface coordinates for cutouts, gaskets and panes when the output format supports them. Use `feta project SCENE.json PLAN.json -o POINTS.json` to raycast a batch of planar samples onto the actual mesh. Subdivide wide patches before projection. Save the outline and projection plan together with the indexed surface you submit. Use `section_loft` when the measured section needs an asymmetric profile in a fixed station plane.
- A side-view ray tangent to a rounded tip gives very little information about depth. A feature that crosses the centerline needs front-view evidence or an explicit width assumption. Trace its centerline and off-center edges in a second view. Join corresponding edges, check winding on mirrored portions, and check that seams and duplicate transparent faces do not create visible gaps. Inspect the center of the front view as well as both sides.

## Measure the correction

Render the old and new GLBs from the same registered camera for each view. A transparent background makes an exterior mask easy to measure. Inspect a shaded close-up for overlapping skins, clipped glazing and interior parts projecting through the shell.

Sample upper and lower edges at the same horizontal pixels. Measure front widths, aperture edges and centerline coverage at the same heights. Record signed screen-space error as `rendered − reference`. Positive horizontal error points right. Positive vertical error points down. Preserve the sign and landmark of the worst residual alongside an average absolute error. If only a side reference exists, describe front-view checks as internal geometry checks.

The included comparator accepts one coordinate per CSV row. Use separate rows for both axes of a corner. An example with illustrative measurements follows.

```csv
view,landmark,axis,reference_px,before_px,after_px,px_per_m
side,lower shell at station 1.5,v,260,240,258,80
front,left aperture edge at sill,u,120,138,122,95
front,right aperture edge at sill,u,308,291,306,95
```

Run the helper from the skill folder.

```sh
python3 scripts/compare_landmarks.py measurements.csv
```

The JSON report gives per-landmark signed errors in pixels and metres plus mean absolute errors by view and axis. Keep the measurement CSV with the editable model when a later agent needs to reproduce the fit.
