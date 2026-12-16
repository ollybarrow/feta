"""Run two offline design studies with Feta's JSON Lines interface. Python 3.9+."""
import argparse
from base64 import b64decode
from io import BytesIO
import json
from pathlib import Path
import subprocess
from zipfile import ZipFile


def require(result, step):
    if not result.get("pass"):
        raise RuntimeError(f"{step} failed. Inspect the saved reports before proceeding.")


def write(path, data):
    with path.open("x", encoding="utf-8") as file:
        json.dump(data, file, indent=2, allow_nan=False)
        file.write("\n")


def beam_study(call, out):
    # Fixed 200 mm cantilever with a 10 N point load at the free end.
    source = {"version": 1, "name": "Cantilever", "parts": [
        {"name": "bar", "shape": {"type": "box", "size": [0.2, 0.002, 0.010]}}
    ]}
    rules = dict(
        loadCase={"part": "bar", "spanAxis": "x", "loadAxis": "y", "support": "fixed_min",
                  "material": "aluminum_6061_t6", "maxDeflectionMm": 1,
                  "loads": [{"at": 1, "forceN": -10}]},
        requirements=[{"metric": "safety_factor", "min": 3}],
        manufacture={"wallMm": 1, "overhangDeg": 45},
    )
    experiment = dict(
        scene=source, ranges={"height": [0.002, 0.012]},
        plan={"parameters": {"height": 0.002}, "dimensions": [
            {"part": "bar", "path": "/shape/size/1", "value": "$height"}]},
        **rules,
    )
    write(out / "beam-input.json", experiment)
    failure = call("investigate_failure", scene=source, **rules)
    write(out / "beam-diagnosis.json", failure)
    if failure["loadCase"]["pass"]:
        raise RuntimeError("Expected the original section to fail the load case")
    repair = call("repair_until_valid", **experiment, budget=32, visual={"requiredParts": ["bar"]})
    write(out / "beam-repair.json", repair)
    require(repair, "Beam repair")
    search = call("generate_alternatives", **experiment, budget=256, objectives=[
        {"metric": "beam_mass_g", "direction": "min"},
        {"metric": "max_deflection_mm", "direction": "min"}])
    write(out / "beam-search.json", search)
    require(search, "Beam search")
    review = call("review_like_engineer", scene=search["best"]["scene"], **rules)
    write(out / "beam-review.json", review)
    require(review, "Independent beam review")
    return {"trials": search["evaluated"], "feasible": search["passed"],
            "repairTrials": repair["evaluated"], "firstRepairMm": 1000 * repair["best"]["overrides"]["height"],
            "lightestSampleMm": 1000 * search["best"]["overrides"]["height"],
            "physical": review["physicalStatus"]}


def enclosure_study(call, out, step):
    # These are illustrative thermal resistances, loads and purchase costs.
    # Replace them with characterised inputs before drawing product conclusions.
    network = dict(nodes=[{"fixedC": 25}, {"powerW": 3}, {"powerW": 5}],
                   links=[{"a": 1, "b": 0, "resistanceKPerW": 2},
                          {"a": 2, "b": 1, "resistanceKPerW": 3}], maxTemperatureC=65)
    thermal = call("simulate_thermal", **network)
    write(out / "thermal.json", {"input": network, "result": thermal})
    require(thermal, "Thermal network")
    kits = {}
    for thickness in (1.8, 2.4, 3.2):
        name = f"gauge-{thickness:g}"
        kit = call("design_product", brief="Vented sensor enclosure", sizeMm=[92, 28, 64],
                   thicknessMm=thickness, mountPatternMm=[58, 49], portMm=[14, 8], vents=4,
                   engineering={"process": "fdm", "peakC": thermal["maxTemperatureC"]},
                   budget=15, purchasedCost=3.50)
        if not kit["pass"]:
            write(out / f"{name}-review.json", kit)
            require(kit, name)
        kits[name] = kit
    comparison = call("compare_prototypes",
                      prototypes=[{"name": name, "scene": k["scene"]} for name, k in kits.items()],
                      requirements=[{"part": "lid", "metric": "span_y_mm", "min": 2.2},
                                    {"metric": "span_y_mm", "max": 35}],
                      visual={"requiredParts": ["base", "lid", "frame"]})
    write(out / "comparison.json", comparison)
    require(comparison, "Gauge comparison")
    winner = comparison["best"]["name"]
    kit = kits[winner]
    stock = kit["engineering"]["selected"]
    write(out / "assembly.json", kit["scene"])
    write(out / "design.json", kit["design"])
    write(out / "assembly-guide.json", {k: v for k, v in kit.items() if k not in ("scene", "design")})
    if step:
        cad = call("cad_build", design=kit["design"], format="step")
        (out / "assembly.step").write_bytes(b64decode(cad.pop("dataBase64"), validate=True))
        write(out / "cad-checks.json", cad)
    # Pack the separate empty panels on one bed. Only this private session changes.
    revision = call("load", scene=kit["scene"])["revision"]
    for fmt in ("glb", "pdf"):
        artifact = call("export", format=fmt, ifRevision=revision)
        (out / f"assembly.{fmt}").write_bytes(b64decode(artifact["dataBase64"], validate=True))
    bed = call("scene_pack", bed=[0.25, 0.22], gap=0.008, origin=[0, 0, 0], ifRevision=revision)["scene"]
    review = call("review_like_engineer", scene=bed, team={
        "brief": "Check panel layout on the bed and the proposed supply lead voltage drop.",
        "clearanceMm": 2, "maxSizeMm": [250, 30, 220],
        "wire": {"awg": 20, "current_a": 1.5, "max_drop_mv": 200, "one_way_mm": 1500, "temperature_c": 40}},
        manufacture={"wallMm": stock["minWallMm"], "overhangDeg": 45},
        visual={"requiredParts": ["base", "lid", "frame"]})
    write(out / "bed-review.json", review)
    require(review, "Panel and wire review")
    bundle = call("prepare_production", scene=bed, process="fdm", minWallMm=stock["minWallMm"],
                  material=stock["material"], densityGcm3=stock["densityGcm3"], pricePerKg=stock["pricePerKg"])
    data = b64decode(bundle.pop("dataBase64"), validate=True)
    write(out / "production-review.json", bundle)
    require(bundle, "Production screen")
    with ZipFile(BytesIO(data)) as archive:
        if archive.testzip() or not {"model.3mf", "assembly.pdf", "bom.csv"}.issubset(archive.namelist()):
            raise RuntimeError("Incomplete production archive")
    (out / "production.zip").write_bytes(data)
    return {"winner": winner, "envelopeMm": kit["envelopeMm"], "stock": stock["material"],
            "solidMassG": round(kit["massG"], 2), "physical": review["physicalStatus"],
            "production": bundle["status"], "step": step}


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("feta", type=Path)
    parser.add_argument("output", type=Path, help="New directory for the two studies")
    parser.add_argument("--step", action="store_true", help="Also build analytic STEP with Open CASCADE")
    args = parser.parse_args()
    args.output.mkdir(parents=True)
    with subprocess.Popen([args.feta.resolve(), "serve"], stdin=subprocess.PIPE,
                          stdout=subprocess.PIPE, text=True, encoding="utf-8") as server:
        def call(operation, **arguments):
            print(json.dumps({"op": operation, "args": arguments}, allow_nan=False),
                  file=server.stdin, flush=True)
            response = json.loads(server.stdout.readline())
            if not response["ok"]:
                raise RuntimeError(f"{operation} failed with {response.get('error')}")
            return response["result"]

        report = {"beam": beam_study(call, args.output),
                  "enclosure": enclosure_study(call, args.output, args.step)}
    if server.returncode:
        raise RuntimeError(f"Feta exited with {server.returncode}")
    write(args.output / "summary.json", report)
    print(json.dumps(report, indent=2))


if __name__ == "__main__":
    main()
