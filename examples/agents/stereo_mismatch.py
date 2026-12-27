"""Check a misregistered right crop in an isolated Lumen meter session."""

import argparse
from base64 import b64encode
from pathlib import Path
from tempfile import TemporaryDirectory

import calibrate
from fit_keyholes import server
from fit_surface_views import discover
import intake
import stereo_control
import stereo_survey as survey
from surface import connect, pretty


def test_crop(call, control):
    _, tool = discover(call, control)
    rev, names, _, _, _ = survey.initialize(call, "display")
    before = calibrate.export(call, rev)
    with TemporaryDirectory() as folder:
        views = survey.survey(survey.VISOR, Path(folder))
    # The second image comes from a crop 12 pixels higher up the sensor,
    # but the packaging mistake left the original principal point in place.
    right = views[1]
    x, y = right["principalPx"]
    raw = survey.image(survey.VISOR, right["eye"], right["focalPx"], [x, y+12])
    right["markers"]["imageBase64"] = b64encode(raw).decode("ascii")
    args = dict(name=survey.VISOR, unit="mm", flip=True, tolerance=.3)
    if control:
        args["grid"] = stereo_control.triangulate(views)
    else:
        args["views"] = views
    step = dict(op=tool, args=args, replace=True)
    job = dict(ifRevision=rev, steps=[dict(op="model_recipe", args=dict(steps=[step]))])
    if control:
        # Only a throwaway session, to score the delivered error on the old path.
        result = call("transaction", job)
        if not result["committed"]:
            raise ValueError("Expected the control to accept its own XYZ samples")
        after = calibrate.export(call, result["revision"])
        checks = survey.witnesses(names)
        error = intake.score(call, after["glb"], checks, True)
        if error["pass"]:
            raise ValueError("Expected the shifted survey to miss the independent drawing")
        return dict(committed=True, outsideTolerance=error["outsideTolerance"],
                    heldOutPeakMm=error["maxErrorMm"])

    try:
        call("transaction", job)
    except RuntimeError as error:
        if "reprojection" not in str(error):
            raise
        if calibrate.export(call, rev) != before:
            raise ValueError("Rejected survey changed the original files") from error
        return dict(committed=False, cause="reprojection", revision=rev, identicalExports=True)
    raise ValueError("A misregistered crop must fail before changing the visor")


def main():
    parser = argparse.ArgumentParser(description=__doc__, allow_abbrev=False)
    parser.add_argument("feta")
    parser.add_argument("--control", action="store_true")
    args = parser.parse_args()
    with server(args.feta) as child:
        print(pretty(test_crop(connect(child), args.control)), end="")


if __name__ == "__main__":
    main()
