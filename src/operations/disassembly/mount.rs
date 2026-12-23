//! Plan a floor-to-wall transfer in the assembled frame. The first removable
//! part has already passed a continuous upward sweep against every other part.
use super::{Fault, Session};
use crate::collision::bvh::Bounds;
use serde::Deserialize;
use serde_json::{json, Value};

#[derive(Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub(super) struct Mount {
    part: String,
    height_mm: f64,
    #[serde(default)]
    ridge: bool,
    #[serde(default)]
    drop: bool,
}

pub(super) fn schema(name: &Value) -> Value {
    json!({
        "type":"object","additionalProperties":false,"required":["part","heightMm"],
        "description":"Stage a wall mount in the offline viewer. Select the first +Y removal. The rest of the assembly stays fixed.",
        "properties":{
            "part":name,
            "heightMm":{"type":"number","exclusiveMinimum":0,"maximum":5000,
                "description":"Height of the seated part's bounding box centre above the floor, in mm."},
            "drop":{"type":"boolean","default":false,
                "description":"Plan a full pull off the supports, tip and gravity drop. Returns the turn clearance and floor contact poses."},
            "ridge":{"type":"boolean","default":false,
                "description":"Add the illustrative human and paint treatment for the Ridge snowboard example."}
        }
    })
}

impl Mount {
    pub(super) fn transfer(&self, session: &Session, step: &Value) -> Result<Value, Fault> {
        if step["part"] != self.part || step["direction"] != "+y" {
            return Err(
                "mount.part must be the first removal, along +y. Check before and directions."
                    .into(),
            );
        }
        if !(0. < self.height_mm && self.height_mm <= 5000.) {
            return Err("mount.heightMm must be positive and at most 5000".into());
        }
        let meshes = session.meshes();
        let bounds = |moving| {
            Bounds::of(
                meshes
                    .iter()
                    .filter(|mesh| (mesh.name == self.part) == moving)
                    .flat_map(|mesh| {
                        mesh.indices
                            .iter()
                            .map(|&i| mesh.positions[i as usize].map(f64::from))
                    }),
            )
        };
        let p = bounds(true);
        let fixed = bounds(false);
        let centre = |k: usize| (p.low[k] + p.high[k]) * 0.5;
        let floor = centre(1) - self.height_mm * 0.001;
        if floor >= p.low[1] || floor > fixed.low[1] {
            return Err(
                "mount.heightMm places the floor through the assembly or leaves no lift".into(),
            );
        }
        let wall = p.low[2].min(fixed.low[2]);
        let extent =
            (fixed.high[0].max(p.high[0]) - centre(0)).max(centre(0) - fixed.low[0].min(p.low[0]));
        // Z separation throughout the rise, Y separation throughout the
        // approach, then reverse a prefix of the verified extraction ray.
        let gap = (extent * 0.2).clamp(0.01, 0.16);
        let reach = (fixed.high[2] - p.low[2] + gap).max(gap);
        let top = (fixed.high[1] - p.low[1] + gap).max(gap);
        let start = floor - p.low[1];
        let width = p.high[0] - p.low[0];
        let height = p.high[1] - p.low[1];
        if self.ridge
            && [
                width - 1.56,
                height - 0.297739,
                p.high[2] - p.low[2] - 0.202,
                self.height_mm * 0.001 - 1.4,
                reach - 0.196,
                top - 0.279739,
            ]
            .iter()
            .any(|diff| diff.abs() > 1e-4)
        {
            return Err(
                "mount.ridge requires the Ridge fixture at 1400 mm. Omit ridge for other models."
                    .into(),
            );
        }
        let size = 1f64
            .max(extent / 0.87)
            .max((top + p.high[1] - floor) / 2.7)
            .max((fixed.high[2].max(p.high[2] + reach) - wall) / 3.);
        let mut report = json!({
            "part":self.part,"ridge":self.ridge,"room":{"floor":floor,"wall":wall,"x":centre(0),"size":size},
            "offsetsM":[[0.,start,reach],[0.,top,reach],[0.,top,0.],[0.,0.,0.]],
            "timesS":[1.35,2.65,3.85,5.45],"durationS":9.3,
            "clearanceMm":{"lift":(p.low[2]+reach-fixed.high[2])*1000.,
                           "approach":(p.low[1]+top-fixed.high[1])*1000.},
            "scope":"Rigid part only. Bounding-box separation during lift and approach, reversed +Y sweep for seating. Room, person, loads and grip are illustrative."
        });
        if self.drop {
            let points = meshes
                .iter()
                .filter(|mesh| mesh.name == self.part)
                .flat_map(|mesh| mesh.indices.iter().map(|&i| mesh.positions[i as usize]));
            report["drop"] =
                super::drop::plan(points, p, fixed.high[2], reach, centre(1) + top - floor)?;
        }
        Ok(report)
    }
}
