"""Verify the final surface separation for the named pair in a placement request."""

import base64
import math

NATIVE_MM = 0.001
PACKED_MM = 0.05


def finite(x):
    return type(x) in (int, float) and math.isfinite(x)


def xyz(values):
    if not isinstance(values, list) or len(values) != 3 or not all(map(finite, values)):
        raise ValueError("Expected three finite coordinates")
    return values


def requested_gap(preview):
    if (not isinstance(preview, dict) or "targetDeltaMm" not in preview
            or preview.keys() - {"targetDeltaMm", "surfaceGapMm"}):
        raise ValueError("--from-preview requires targetDeltaMm and allows optional surfaceGapMm")
    if "surfaceGapMm" not in preview:
        return None
    value = preview["surfaceGapMm"]
    if not finite(value) or not 0 <= value <= 1_000_000:
        raise ValueError("surfaceGapMm must be a finite number from 0 to 1,000,000 mm")
    return value


def minimum(call, pair, glb=None):
    args = dict(pair)
    if glb is not None:
        args["glbBase64"] = base64.b64encode(glb).decode("ascii")
    result = call("measure_between", args)
    if glb is not None and result.get("source") != "glb":
        raise ValueError("Expected the minimum on the supplied GLB. Check the Feta version.")
    if result["units"] != "m" or not finite(result["distance"]) or result["distance"] < 0:
        raise ValueError("Expected a finite surface gap in metres")
    a, b = result["points"]
    points = [[v * 1000 for v in xyz(p)] for p in (a, b)]
    distance = result["distance"] * 1000
    if not math.isclose(math.dist(*points), distance, abs_tol=1e-6):
        raise ValueError("Gap witnesses do not match the measured distance")
    return distance, points


def verify_gap(call, revision, a, b, target, glb):
    # The closest triangles may differ between the editable and Packed versions.
    # Query both complete meshes independently of the user's original picks.
    pair = dict(a=a, b=b, ifRevision=revision)
    native, native_points = minimum(call, pair)
    if abs(native - target) > 2 * NATIVE_MM:
        raise ValueError(f"Native surface gap {native:g} mm differs from requested {target:g} mm")
    delivered, delivered_points = minimum(call, pair, glb)
    if abs(delivered - target) > 2 * PACKED_MM:
        raise ValueError(f"Delivered surface gap {delivered:g} mm differs from requested {target:g} mm")
    return dict(a=a, b=b, targetMm=target,
                nativeMm=native, nativePointsMm=native_points, nativeToleranceMm=2 * NATIVE_MM,
                deliveredMm=delivered, deliveredPointsMm=delivered_points,
                deliveredToleranceMm=2 * PACKED_MM, deliveredMethod="minimum")
