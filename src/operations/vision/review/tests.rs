use super::*;

#[test]
fn design_inspection_rejects_standalone_options() {
    for args in [
        json!({"scene":null}),
        json!({"ifRevision":0}),
        json!({"autoCorrect":false}),
        json!({"images":false}),
        json!({"views":["unknown"]}),
    ] {
        assert!(Inspection::new(args).is_err());
    }
}

#[test]
fn trials_share_calibration_and_work_limit() {
    let args = json!({"views":["front"],"size":64,"requiredParts":["plate"],
            "references":[{"view":"front","imageBase64":super::super::FRONT,"widthMm":32}]});
    let mut evaluator = Inspection::new(args.clone()).unwrap();
    let plate = |width: f64| {
        let mut source = Session::default();
        let scene = json!({"version":1,"name":"Test","parts":[{"name":"plate",
                "shape":{"type":"box","size":[width,0.02,0.004]}}]});
        source.load(serde_json::from_value(scene).unwrap()).unwrap();
        source
    };
    let large = plate(0.064);
    let correct = plate(0.032);
    let report = evaluator.evaluate(&large).unwrap();
    assert_eq!(report["pass"], false);
    assert_eq!(report["dimensions"][0]["targetMm"], 32.0);
    let before = evaluator.review.budget;
    let report = evaluator.evaluate(&correct).unwrap();
    assert_eq!(report["pass"], true);
    assert_eq!(report, inspect(&correct, args).unwrap());
    // Leave just enough budget for one more trial.
    evaluator.review.budget = before - evaluator.review.budget;
    assert_eq!(evaluator.evaluate(&correct).unwrap(), report);
    assert_eq!(evaluator.review.budget, 0);
    assert_eq!(
        evaluator.evaluate(&correct).unwrap_err().code,
        "inspection_budget"
    );
    assert_eq!(
        evaluator.evaluate(&large).unwrap_err().code,
        "inspection_budget"
    );
}
