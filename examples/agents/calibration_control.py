"""Control for calibrate.py on older Feta. Use only in its disposable MCP session."""

from math import sqrt


def search(call, apply, plan, revision):
    """Rebuild and measure each trial through the public MCP interface."""
    recipe = plan.copy()
    spec = recipe.pop("fit")
    name = spec["parameter"]
    initial = recipe.get("overrides", {}).get(name, recipe["parameters"][name])
    scores = []
    changed = set()

    def rebuild(value):
        nonlocal revision
        overrides = {**recipe.get("overrides", {}), name: value}
        result = apply(call, dict(recipe, overrides=overrides), revision)
        revision = result["revision"]
        changed.update(result["changedParts"])

    def sample(value):
        rebuild(value)
        evidence = call("verify_surfaces", dict(checks=spec["targets"], ifRevision=revision))
        squared = sum(row["native"]["rmsErrorMm"]**2 * row["pointCount"]
                      for row in evidence["parts"])
        rms = sqrt(squared / evidence["pointCount"])
        scores.append((rms, value, evidence))
        return rms

    # Both benchmark intervals have distinct endpoints, initial values and trials.
    lo, hi = spec["min"], spec["max"]
    initial_rms = sample(initial)
    sample(lo)
    sample(hi)
    ratio = 0.6180339887498949
    left, right = lo + (hi-lo)*(1-ratio), lo + (hi-lo)*ratio
    a, b = sample(left), sample(right)
    while len(scores) < 20:
        if a <= b:
            hi, right, b = right, left, a
            left = lo + (hi-lo)*(1-ratio)
            a = sample(left)
        else:
            lo, left, a = left, right, b
            right = lo + (hi-lo)*ratio
            b = sample(right)

    rms, value, targets = min(scores, key=lambda record: record[0])
    if scores[-1][1] != value:
        rebuild(value)
    verify = call("verify_surfaces", dict(checks=spec["verify"], ifRevision=revision))
    report = dict(parameter=name, initial=initial, value=value, initialRmsMm=initial_rms,
                  rmsMm=rms, evaluations=len(scores), targets=targets, verify=verify)
    return revision, sorted(changed), report
