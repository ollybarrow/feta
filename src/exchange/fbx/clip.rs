//! FBX animation uses Euler degrees, centimetres and signed 64-bit KTime ticks.
mod curves;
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
mod tests;
