//! FBX animation uses Euler degrees, centimetres and signed 64-bit KTime ticks.
use super::{array, export};
use crate::{
    animation::{rotate, Track},
    model::Mesh,
};
use std::{
    collections::{HashMap, HashSet},
    fmt::Write,
};

type V = [f64; 3];
type Trs = [V; 3];
const PROPERTIES: [&str; 3] = ["Lcl Translation", "Lcl Rotation", "Lcl Scaling"];
const AXES: [&str; 3] = ["X", "Y", "Z"];
const TICKS_PER_SECOND: f64 = 46_186_158_000.;

#[derive(Default)]
pub(super) struct Clip<'a> {
    pub(super) joints: usize,
    pub(super) channels: usize,
    pub(super) parents: HashMap<&'a str, usize>,
    pub(super) objects: String,
    pub(super) connections: String,
}

// The accepted plan has already passed the same track checks as animation::encode.
pub(crate) fn animated(
    meshes: &[&Mesh],
    name: &str,
    times: &[f32],
    tracks: &[Track],
) -> Result<Vec<u8>, String> {
    let ticks: Vec<_> = times
        .iter()
        .map(|&t| (f64::from(t) * TICKS_PER_SECOND).round() as i64)
        .collect();
    if ticks.is_empty() || ticks.windows(2).any(|t| t[0] >= t[1]) {
        return Err("expected distinct increasing sample times at FBX precision".into());
    }
    let mut clip = Clip {
        joints: tracks.len(),
        ..Default::default()
    };
    // Reserve three IDs per mesh, two per joint, then a stack and a layer.
    let joint = |i: usize| 3 * meshes.len() + 1 + 2 * i;
    let stack = joint(tracks.len());
    let layer = stack + 1;
    let name = name.replace('"', "&quot;");
    let (start, stop) = (ticks[0], ticks[ticks.len() - 1]);
    writeln!(
        clip.objects,
        r#"    AnimationStack: {stack}, "AnimStack::{name}", "" {{
        Properties70:  {{
            P: "LocalStart", "KTime", "Time", "",{start}
            P: "LocalStop", "KTime", "Time", "",{stop}
            P: "ReferenceStart", "KTime", "Time", "",{start}
            P: "ReferenceStop", "KTime", "Time", "",{stop}
        }}
    }}
    AnimationLayer: {layer}, "AnimLayer::BaseLayer", "" {{
    }}"#
    )
    .unwrap();
    writeln!(clip.connections, "    C: \"OO\",{layer},{stack}").unwrap();

    let mut names: HashSet<_> = meshes.iter().map(|m| m.name.clone()).collect();
    let mut unique = |mut s: String| {
        while !names.insert(s.clone()) {
            s.push('_');
        }
        s.replace('"', "&quot;")
    };
    for (i, track) in tracks.iter().enumerate() {
        if track.keys.len() != ticks.len() {
            return Err(format!("sample count mismatch for {}", track.name));
        }
        let id = joint(i);
        let parent = track.parent.map_or(0, |p| joint(p) + 1);
        let mut previous = [0.; 3];
        let mut keys = Vec::with_capacity(ticks.len());
        for key in &track.keys {
            let position = std::array::from_fn(|j| 100. * (track.pivot[j] + key.offset[j]));
            previous = euler(key.rotation, previous);
            keys.push([position, previous, key.scale]);
        }
        clip.model(id, parent, &unique(track.name.clone()), keys[0]);

        // Return to rest space before applying child joints and mesh positions.
        // Scaling must precede this rotation in the parent-to-child matrix.
        let [x, y, z, w] = track.basis;
        let inverse = [-x, -y, -z, w];
        let rest = [
            rotate(inverse, track.pivot.map(|d| -100. * d)),
            euler(inverse, [0.; 3]),
            [1.; 3],
        ];
        clip.model(id + 1, id, &unique(format!("{}_rest", track.name)), rest);
        for part in &track.nodes {
            clip.parents.insert(part, id + 1);
        }
        for property in 0..3 {
            // Keep a playable take even for a completely stationary rig.
            let fallback = i + 1 == tracks.len() && property == 2 && clip.channels == 0;
            if fallback || keys.iter().any(|k| k[property] != keys[0][property]) {
                clip.channel(layer, id, property, &ticks, &keys);
            }
        }
    }
    export(meshes, clip)
}

impl Clip<'_> {
    fn model(&mut self, id: usize, parent: usize, name: &str, trs: Trs) {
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

    fn channel(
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

// XYZ Euler angles for Rz * Ry * Rx. Choose the equivalent representation
// nearest the preceding sample to carry full turns through ±180 degrees.
fn euler([x, y, z, w]: [f64; 4], prev: V) -> V {
    let a = 2. * (w * x + y * z);
    let b = 1. - 2. * (x * x + y * y);
    let sin_y = 2. * (w * y - z * x);
    let cos_y = a.hypot(b);
    let ry = sin_y.atan2(cos_y).to_degrees();
    let (rx, rz) = if cos_y < 1e-10 {
        // At gimbal lock only rx - sign(ry) * rz is determined.
        (
            2. * x.atan2(w).to_degrees() + ry.signum() * prev[2],
            prev[2],
        )
    } else {
        (
            a.atan2(b).to_degrees(),
            (2. * (w * z + x * y))
                .atan2(1. - 2. * (y * y + z * z))
                .to_degrees(),
        )
    };
    let unwrap =
        |v: V| -> V { std::array::from_fn(|i| v[i] + 360. * ((prev[i] - v[i]) / 360.).round()) };
    let first = unwrap([rx, ry, rz]);
    let second = unwrap([rx + 180., 180. - ry, rz + 180.]);
    let distance = |v: V| {
        v.iter()
            .zip(prev)
            .map(|(a, b)| (a - b).powi(2))
            .sum::<f64>()
    };
    if distance(first) <= distance(second) {
        first
    } else {
        second
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::animation::Key;

    #[test]
    fn euler_curves_keep_multiple_turns_through_poles() {
        for axis in 0..3 {
            for step in [-90., 90.] {
                let mut prev = [0.; 3];
                for i in 0..=12 {
                    let angle: f64 = step * i as f64;
                    let (s, c) = (angle.to_radians() / 2.).sin_cos();
                    let mut q = [0., 0., 0., c];
                    q[axis] = s;
                    let mut expected = [0.; 3];
                    expected[axis] = angle;
                    prev = euler(q, prev);
                    for (value, target) in prev.iter().zip(expected) {
                        assert!((value - target).abs() < 1e-8, "{prev:?} != {expected:?}");
                    }
                }
            }
        }
    }

    #[test]
    fn clip_binds_parts_through_parent_and_inverse_pivots() {
        let panel = |name: &str| Mesh {
            name: name.into(),
            positions: vec![[0.; 3], [1., 0., 0.], [0., 1., 0.]],
            indices: vec![0, 1, 2],
            ..Mesh::default()
        };
        let (fixed, slider, link) = (panel("base"), panel("slide"), panel("shaft"));
        let meshes = [&fixed, &slider, &link];
        let rest = Key {
            rotation: [0., 0., 0., 1.],
            offset: [0.; 3],
            scale: [1.; 3],
        };
        let slide = Track {
            name: "slide".into(),
            parent: None,
            nodes: vec!["slide".into()],
            pivot: [0.5, 0., 0.],
            basis: rest.rotation,
            keys: vec![
                rest,
                Key {
                    offset: [0.125, 0., 0.],
                    ..rest
                },
            ],
        };
        let basis = [0., 0., 1., 0.];
        let stretch = Track {
            name: "stretch".into(),
            parent: Some(0),
            nodes: vec!["shaft".into()],
            pivot: [0., 0.5, 0.],
            basis,
            keys: vec![
                Key {
                    rotation: basis,
                    ..rest
                },
                Key {
                    scale: [1., 1.5, 1.],
                    ..rest
                },
            ],
        };
        let tracks = [slide, stretch];
        let text =
            String::from_utf8(animated(&meshes, "move", &[0., 0.5], &tracks).unwrap()).unwrap();
        assert!(text.contains(r#""AnimStack::move""#));
        assert!(text.contains(r#"Model: 10, "Model::slide_", "Null""#));
        assert!(text.contains(r#"P: "Lcl Translation", "Lcl Translation", "", "A",0,50,0"#));
        for pair in [
            "1,0", "4,11", "7,13", "10,0", "11,10", "12,11", "13,12", "15,14",
        ] {
            assert!(text.contains(&format!("C: \"OO\",{pair}\n")), "{pair}");
        }
        assert_eq!(text.matches("AnimationCurveNode: ").count(), 3);
        assert_eq!(text.matches("a: 0,23093079000\n").count(), 9);
        assert!(text.contains("a: 50,62.5\n"));
        assert!(text.contains("a: 1,1.5\n"));
        assert!(animated(&meshes, "move", &[0., 1e-12], &tracks).is_err());
    }
}
