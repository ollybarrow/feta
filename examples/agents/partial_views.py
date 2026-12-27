"""Rebuild curved parts from one complete reference and two partial dot photographs."""

import calibrate
import fit_surface_views as fit
import stereo_survey as survey
from surface import pretty

BRIEFS = {
    "display": ("Bend this visor to match all three calibrated views. Two have hidden dots. "
                "Leave the display, case and mounting posts fixed."),
    "caldera": ("Reshape this intake vane and the other seven from the three dot surveys. "
                "Some dots are hidden. Keep the lights, grille and everything else fixed."),
}


def capture(name, folder):
    # Distinct raised baselines separate projected rays. Neither secondary
    # photograph sees a complete grid and no visibility mask is sent.
    return [
        survey.capture(name, folder, "left", -500),
        survey.capture(name, folder, "low", 500, rise=890, roll=-27,
                       hidden=0, size=(2048, 1440), order="epipolar"),
        survey.capture(name, folder, "high", 500, rise=1200, roll=27,
                       hidden=4, size=(2048, 1440), order="epipolar"),
    ]


def check(fit_report):
    stats = fit_report["correspondence"]
    if (stats["matchedPerView"] != [25, 20, 20] or stats["observations"] != 65
            or stats["minViewsPerPoint"] != 2):
        raise ValueError("Unexpected coverage of the partial photographs")


def baseline(call, calls, ranked, output, before, request, recipe):
    # The original native tool groups dots in disjoint bands. Use exactly
    # the same PNGs and camera parameters with its supported column order.
    steps = recipe["steps"]
    for step in steps:
        for view in step["args"]["views"][1:]:
            view["markers"]["order"] = "columns"
    groups = [steps] + ([[step] for step in steps] if len(steps) > 1 else [])
    rev = request["revision"]
    for group in groups:
        job = dict(ifRevision=rev, steps=[dict(op="model_recipe", args=dict(recipe, steps=group))])
        try:
            call("transaction", job)
        except RuntimeError as error:
            if "found 20 isolated markers, expected 25" not in str(error):
                raise
        else:
            raise ValueError("Unexpected success with a partial grid on the ordered path")
    if calibrate.export(call, rev) != before:
        raise ValueError("A rejected job changed the source scene or GLB")
    summary = dict(control=True, parts=len(steps), imageCount=3*len(steps), committed=False,
                   identicalExports=True, nativeTriangulations=0, totalToolCalls=len(calls))
    (output / "seed.glb").write_bytes(before["glb"])
    (output / "seed.json").write_bytes(before["json"])
    report = dict(summary, calls=calls, discovery=ranked)
    for label, data in [("request", request), ("recipe", recipe), ("report", report)]:
        (output / f"{label}.json").write_text(pretty(data), encoding="utf-8")
    return summary


def run(send, case, output, control):
    return fit.run(send, case, output, False, instruction=BRIEFS[case], capture=capture,
                   marker_order="columns" if control else "epipolar",
                   views=3, check=check, reject=baseline if control else None)


if __name__ == "__main__":
    fit.main(run, __doc__, "Check that ordered matching rejects each partial capture")
