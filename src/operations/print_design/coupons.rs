use super::*;

pub(super) fn specs() -> Vec<Value> {
    vec![
        spec("print_hole_gauge","Generate an editable CAD calibration strip with a row of through holes at increasing diameters. Web is the minimum space between holes and around the edge.", &[
            range("startMm",3.,0.05,100.),range("stepMm",0.1,0.001,10.),count("samples",6,2,32),
            range("webMm",2.,0.05,50.),range("thicknessMm",3.,0.05,100.)]),
        spec("print_bridge_coupon","Create an editable CAD bridge specimen for an unsupported span between two piers, with the underside of the deck at clearanceMm.", &[
            range("spanMm",30.,0.1,500.),range("clearanceMm",10.,0.1,200.),range("pierMm",5.,0.1,100.),
            range("depthMm",12.,0.1,100.),range("deckMm",1.,0.05,50.)]),
        spec("print_thin_wall_coupon","Generate a CAD comb of progressively thicker ribs on a common base for testing the smallest printable wall. Gap is the free space between ribs.", &[
            range("startMm",0.3,0.05,10.),range("stepMm",0.1,0.001,5.),count("samples",6,2,32),
            range("gapMm",3.,0.05,50.),range("baseMm",2.,0.05,50.),range("heightMm",8.,0.05,100.),range("depthMm",15.,0.1,100.)]),
    ]
}

pub(super) fn build(s: &Session, op: &str, a: &Value) -> Result<Value, Fault> {
    let n = |k: &str| a[k].as_f64().unwrap();
    let mut features = Vec::new();
    let mut samples = Vec::new();
    let mut output = "base".to_owned();
    let size = match op {
        "print_bridge_coupon" => {
            let (span, h, d) = (n("spanMm"), n("clearanceMm"), n("depthMm"));
            let height = h + n("deckMm");
            let size = [span + 2. * n("pierMm"), height, d];
            features
                .push(json!({"id":"blank","op":"box","center_mm":[0,height/2.,0],"size_mm":size}));
            // Extend the cut beyond the bottom and both ends to avoid coincident faces.
            features.push(json!({"id":"opening","op":"box","center_mm":[0,(h-1.)/2.,0],"size_mm":[span,h+1.,d+2.]}));
            features.push(json!({"id":"bridge","op":"subtract","target":"blank","tool":"opening"}));
            output = "bridge".into();
            size
        }
        "print_hole_gauge" | "print_thin_wall_coupon" => {
            let holes = op == "print_hole_gauge";
            let count = a["samples"].as_u64().unwrap();
            let last = n("startMm") + n("stepMm") * (count - 1) as f64;
            let (gap, base, depth) = if holes {
                (n("webMm"), n("thicknessMm"), last + 2. * n("webMm"))
            } else {
                (n("gapMm"), n("baseMm"), n("depthMm"))
            };
            let width = (gap + (n("startMm") + last) / 2.) * count as f64 + gap;
            features.push(json!({"id":"base","op":"box","size_mm":[width,base,depth],"center_mm":[0,base/2.,0]}));
            let mut left = -width / 2. + gap;
            for i in 0..count {
                let value = n("startMm") + n("stepMm") * i as f64;
                let x = left + value / 2.;
                let id = format!("sample_{}", i + 1);
                if holes {
                    features.push(json!({"id":id,"op":"hole","target":output,"axis":"y","center_mm":[x,0,0],"diameter_mm":value}));
                    samples.push(json!({"centreXMm":x,"diameterMm":value}));
                } else {
                    let rib = format!("rib_{}", i + 1);
                    let h = n("heightMm") + base / 2.;
                    features.push(json!({"id":rib,"op":"box","size_mm":[value,h,depth],"center_mm":[x,(base+h)/2.,0]}));
                    features.push(json!({"id":id,"op":"union","target":output,"tool":rib}));
                    samples.push(json!({"centreXMm":x,"wallMm":value}));
                }
                output = id;
                left += value + gap;
            }
            [
                width,
                if holes { base } else { base + n("heightMm") },
                depth,
            ]
        }
        _ => return Err("unknown test piece".into()),
    };
    let design = json!({"version":1,"name":op.replace('_'," "),"units":"mm","features":features,"outputs":[output]});
    crate::cad::tools::run(s, "cad_history", json!({"design":design}))?;
    Ok(
        json!({"design":design,"recipe":{"op":op,"args":a},"sizeMm":size,"samples":samples,"up":"Y"}),
    )
}
