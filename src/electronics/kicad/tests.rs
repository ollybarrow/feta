use super::*;

#[test]
fn board_roundtrip_preserves_rotations_layers_drills_and_quoted_values() {
    let plan = json!({
        "version":1, "name":"Test \"PCB\" \\ α", "size_mm":[30.0,20.0], "thickness_mm":1.6,
        "clearance_mm":0.33, "edge_clearance_mm":0.5,
        "holes":[{"at_mm":[27.0,17.0],"diameter_mm":2.5}],
        "components":[{
            "reference":"MH1","footprint":"Feta:Connector","rotation_deg":90.0,
            "at_mm":[5.0,10.0],"body_mm":[5.0,2.0,5.0],"color":"#301155","value":"Input",
            "pads":[
                {"pin":"1","at_mm":[1.5,0.0],"size_mm":[2.0,2.0],"drill_mm":1.0,"shape":"circle","net":"REF"},
                {"pin":"2","at_mm":[-1.5,0.0],"size_mm":[2.0,1.0],"drill_mm":0.0,"shape":"oval","net":""}
            ]
        }],
        "traces":[
            {"net":"REF","layer":"F.Cu","width_mm":0.25,"points_mm":[[5.0,8.5],[15.0,8.5],[25.0,18.5]]},
            {"net":"REF","layer":"B.Cu","width_mm":0.25,"points_mm":[[5.0,8.5],[25.0,8.5]]}
        ]
    });
    let pcb = export(&plan).unwrap();
    assert!(pcb.contains(r#"(property "Reference" "MH2""#));
    assert!(pcb.contains(r#"(pad "2" smd oval (at -1.500000 0.000000 90.000000)"#));
    assert_eq!(import(pcb.as_bytes()).unwrap(), plan);
}

fn board(items: &str) -> String {
    format!(
        r#"(kicad_pcb (general (thickness 1.6))
        (net 3 "SIG")
        (gr_line (start 20 15) (end 60 15) (layer "Edge.Cuts"))
        (gr_line (start 60 15) (end 60 45) (layer "Edge.Cuts"))
        (gr_line (start 20 45) (end 60 45) (layer "Edge.Cuts"))
        (gr_line (start 20 15) (end 20 45) (layer "Edge.Cuts"))
        {items})"#
    )
}

#[test]
fn shifted_outline_and_rotated_foreign_footprint_preserve_pin_positions() {
    let pcb = board(
        r#"
        (footprint "Test:J" (layer "F.Cu") (at 30 25 90)
            (property "Reference" "J1")
            (pad "1" smd rect (at 0 0) (size 1 2) (layers "F.Cu") (net 3 "SIG"))
            (pad "2" smd rect (at 4 0 90) (size 2 1) (layers "F.Cu"))
            (pad "" np_thru_hole circle (at 2 3) (size 1 1) (drill 1) (layers "*.Cu" "*.Mask")))
        (segment (start 30 25) (end 42 25) (width 0.3) (layer "F.Cu") (net 3))"#,
    );
    let plan = import(pcb.as_bytes()).unwrap();
    assert_eq!(plan["size_mm"], json!([40.0, 30.0]));
    let part = &plan["components"][0];
    assert_eq!(part["at_mm"], json!([10.0, 8.0]));
    assert_eq!(part["body_mm"], json!([6.0, 1.0, 2.0]));
    assert_eq!(part["pads"][0]["at_mm"], json!([-2.0, 0.0]));
    assert_eq!(part["pads"][0]["size_mm"], json!([2.0, 1.0]));
    assert_eq!(plan["holes"][0]["at_mm"], json!([13.0, 8.0]));
    assert_eq!(plan["traces"][0]["net"], "SIG");
    assert_eq!(
        plan["traces"][0]["points_mm"],
        json!([[10.0, 10.0], [22.0, 10.0]])
    );
}

#[test]
fn unsupported_geometry_and_ambiguous_nets_do_not_disappear() {
    for item in [
        "(via)", "(zone)", "(arc)", "(net 3 GND)", "(net 4 SIG)",
        "(footprint Back (layer B.Cu))", "(gr_circle (layer Edge.Cuts))",
        "(gr_poly (layer F.Cu))", "(layers (1 In1.Cu signal))",
        "(segment (start 30 25) (end 42 25) (width 0.3) (layer F.Cu) (net 8))",
        "(footprint A (layer F.Cu) (at 25 25) (pad 1 np_thru_hole circle (at 0 0) (size 3 3) (drill 2) (layers *.Cu)))",
        "(footprint A (layer F.Cu) (at 25 25) (property Reference J1) (pad 1 thru_hole rect (at 0 0) (size 3 3) (drill oval 1 2) (layers *.Cu)))",
    ]{
        assert!(import(board(item).as_bytes()).is_err(),"{item}");
    }
    assert!(import(board("").replace("(end 20 45)", "(end 21 45)").as_bytes()).is_err());
}

#[test]
fn invalid_syntax_and_resource_limits() {
    assert!(import(&[0xff]).is_err());
    for invalid in ["(", ")", "(kicad_pcb", "(kicad_pcb)()", "(kicad_pcb \""] {
        assert!(sexp::parse(invalid.as_bytes()).is_err());
    }
    let nested = format!("{}{}", "(".repeat(65), ")".repeat(65));
    assert!(import(board(&nested).as_bytes())
        .unwrap_err()
        .contains("64 levels"));
    assert!(import(board(&format!("(net 2 {})", "X".repeat(97))).as_bytes()).is_err());
}
