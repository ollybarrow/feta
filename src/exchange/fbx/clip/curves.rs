use super::{array, Clip, Trs};
use std::fmt::Write;

const PROPERTIES: [&str; 3] = ["Lcl Translation", "Lcl Rotation", "Lcl Scaling"];
const AXES: [&str; 3] = ["X", "Y", "Z"];
impl Clip<'_> {
    pub(super) fn model(&mut self, id: usize, parent: usize, name: &str, trs: Trs) {
        // RSrs inheritance keeps a link's nonuniform scale in its own basis.
        writeln!(
            self.objects,
            r#"    Model: {id}, "Model::{name}", "Null" {{
        Version: 232
        Properties70:  {{
            P: "InheritType", "enum", "", "",1
            P: "RotationActive", "bool", "", "",1
            P: "RotationOrder", "enum", "", "",0"#
        )
        .unwrap();
        for (prop, [x, y, z]) in PROPERTIES.iter().zip(trs) {
            writeln!(
                self.objects,
                r#"            P: "{prop}", "{prop}", "", "A",{x},{y},{z}"#
            )
            .unwrap();
        }
        self.objects.push_str("        }\n    }\n");
        writeln!(self.connections, "    C: \"OO\",{id},{parent}").unwrap();
    }

    pub(super) fn channel(
        &mut self,
        layer: usize,
        model: usize,
        property: usize,
        ticks: &[i64],
        keys: &[Trs],
    ) {
        let node = layer + 1 + 4 * self.channels;
        self.channels += 1;
        let kind = ["T", "R", "S"][property];
        let prop = PROPERTIES[property];
        let out = &mut self.objects;
        writeln!(out, "    AnimationCurveNode: {node}, \"AnimCurveNode::{kind}\", \"\" {{\n        Properties70:  {{").unwrap();
        for (axis, value) in AXES.iter().zip(keys[0][property]) {
            writeln!(
                out,
                r#"            P: "d|{axis}", "Number", "", "A",{value}"#
            )
            .unwrap();
        }
        out.push_str("        }\n    }\n");
        writeln!(
            self.connections,
            "    C: \"OO\",{node},{layer}\n    C: \"OP\",{node},{model},\"{prop}\""
        )
        .unwrap();
        for (j, axis) in AXES.iter().enumerate() {
            let curve = node + j + 1;
            let initial = keys[0][property][j];
            writeln!(
                out,
                r#"    AnimationCurve: {curve}, "AnimCurve::", "" {{
        Default: {initial}
        KeyVer: 4008"#
            )
            .unwrap();
            array(out, "        ", "KeyTime", ticks.iter().map(|&t| [t]));
            array(
                out,
                "        ",
                "KeyValueFloat",
                keys.iter().map(|k| [k[property][j]]),
            );
            // One run of LINEAR interpolation flags covers the entire curve.
            writeln!(
                out,
                r#"        KeyAttrFlags: *1 {{ a: 4 }}
        KeyAttrDataFloat: *4 {{ a: 0,0,0,0 }}
        KeyAttrRefCount: *1 {{ a: {} }}
    }}"#,
                ticks.len()
            )
            .unwrap();
            writeln!(
                self.connections,
                "    C: \"OP\",{curve},{node},\"d|{axis}\""
            )
            .unwrap();
        }
    }
}
