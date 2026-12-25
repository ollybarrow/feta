//! Synthesize an open crank-rocker on a fixed baseline. All lengths in metres.
use super::{json, Result, Value};
use crate::model::math::V;
use std::f64::consts::{PI, TAU};

pub(super) struct Cycle {
    pub ground: f64,
    pub rocker: f64,
    pub rod: f64,
    pub crank: f64,
    pub swing: f64,
}

fn angle(a: f64, b: f64, opposite: f64) -> f64 {
    ((a * a + b * b - opposite * opposite) / (2. * a * b))
        .clamp(-1., 1.)
        .acos()
}

impl Cycle {
    pub fn fit(ground: f64, rocker: f64, rod: f64, swing: f64) -> Result<Self> {
        if !(5.0..=150.).contains(&swing) || ground <= 0. {
            return Err("require distinct pins and swingDeg from 5 to 150".into());
        }
        // The crank-to-output distance ranges from ground-r to ground+r.
        // Require strict triangle inequalities even at both extremes.
        let mut high = (rod - (ground - rocker).abs()).min(ground + rocker - rod) - 1e-7;
        // At each reversal the crank and rod are collinear. Their combined
        // reaches are rod +/- r. The included angle difference grows with r.
        let sweep = |r| angle(ground, rocker, rod + r) - angle(ground, rocker, rod - r);
        if high <= 0. || sweep(high) < swing.to_radians() {
            return Err("no full-turn crank for this swing and link lengths".into());
        }
        let mut low = 0.;
        for _ in 0..60 {
            let mid = 0.5 * (low + high);
            if sweep(mid) < swing.to_radians() {
                low = mid;
            } else {
                high = mid;
            }
        }
        Ok(Self {
            ground,
            rocker,
            rod,
            crank: high,
            swing,
        })
    }

    // Same branch as mech_four_bar joint B. Disjoint arm envelopes
    // keep the rocker above the baseline and the rod pointing forward.
    pub fn angles(&self, t: f64) -> [f64; 3] {
        let (s, c) = t.sin_cos();
        let (x, y) = (self.ground - self.crank * c, self.crank * s);
        let a = PI - y.atan2(x) - angle(x.hypot(y), self.rocker, self.rod);
        let b = (self.rocker * a.sin() - y).atan2(x + self.rocker * a.cos());
        [t, a, b]
    }

    fn phases(&self) -> Vec<f64> {
        let mut phases: Vec<_> = (0..=240).map(|i| TAU * (i as f64 / 240.)).collect();
        // Include both dead centres exactly, avoiding duplicate FLOAT key times.
        for (reach, offset) in [(self.rod + self.crank, 0.), (self.rod - self.crank, PI)] {
            let t = angle(self.ground, reach, self.rocker) + offset;
            if phases.iter().all(|p| (p - t).abs() > 1e-6) {
                phases.push(t);
            }
        }
        phases.sort_by(f64::total_cmp);
        phases
    }

    // Between angle keys the free-end error is the signed sum of three
    // rotating vectors and vanishes at both ends. The linear interpolation
    // remainder is bounded by max |second derivative| / 8 on a unit interval.
    fn bound(&self, a: [f64; 3], b: [f64; 3]) -> f64 {
        let lengths = [self.crank, self.rocker, self.rod];
        (0..3)
            .map(|i| lengths[i] * (a[i] - b[i]).powi(2))
            .sum::<f64>()
            / 8.
    }

    pub fn report(&self, names: &[String; 5], axis: V, pivots: [V; 4], gap: f64) -> Result<Value> {
        let [a, b, x, y] = pivots;
        let [input, output, rod, first, last] = names.each_ref().map(|name| format!("part:{name}"));
        let [_, start, base] = self.angles(0.);
        let mut phases = self.phases();
        let mut peak: f64 = 0.;
        let mut i = 1;
        while i < phases.len() {
            let (t, u) = (phases[i - 1], phases[i]);
            let error = self.bound(self.angles(t), self.angles(u));
            if error > 0.00005_f64.min(gap / 2.) {
                if phases.len() >= 4096 || u - t < 1e-6 {
                    return Err("cannot bound linkage closure within key budget".into());
                }
                phases.insert(i, (t + u) / 2.);
            } else {
                peak = peak.max(error);
                i += 1;
            }
        }
        let mut rocker = Vec::new();
        let mut coupler = Vec::new();
        for t in phases {
            let [_, alpha, beta] = self.angles(t);
            rocker.push([t / PI, (alpha - start).to_degrees()]);
            coupler.push([t / PI, (beta - base - t).to_degrees()]);
        }
        let motion = json!({"name":"Full crank turn","duration":2,"fps":120,"joints":[
            {"id":"crank","kind":"hinge","parts":[input,first],"axis":axis,"pivot":a,"keys":[[0,0],[2,360]]},
            {"id":"rocker","kind":"hinge","parts":[output,last],"axis":axis,"pivot":b,"keys":rocker},
            {"id":"rod","kind":"hinge","parent":"crank","parts":[rod],"axis":axis,"pivot":x,"keys":coupler}
        ],"checks":[
            {"kind":"attachment","a":names[2],"b":names[4],"anchor":y,"max":0.00005},
            {"kind":"travel","joint":"rocker","min":self.swing-0.05,"max":self.swing+0.05},
            {"kind":"loop","max":0.000001}
        ]});
        Ok(
            json!({"groundMm":self.ground*1000.,"crankMm":self.crank*1000.,
        "rockerMm":self.rocker*1000.,"couplerMm":self.rod*1000.,"swingDeg":self.swing,
        "maxClosureMm":peak*1000.,"sampleCount":rocker.len(),"motion":motion}),
        )
    }
}
