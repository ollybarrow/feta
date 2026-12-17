use super::{Criterion, Fault, Measurements, Metric, Request, Value};
use crate::{collision::bvh::Bounds, operations::spatial};

impl Measurements<'_> {
    fn index(&self, name: &str) -> Result<usize, Fault> {
        self.meshes
            .iter()
            .position(|m| m.name == name)
            .ok_or_else(|| format!("unknown part {name:?}").into())
    }

    fn gap(&mut self, first: usize, second: usize) -> Result<f64, Fault> {
        let pair = (first.min(second), first.max(second));
        if let Some(gap) = self.gaps.get(&pair) {
            return Ok(*gap);
        }
        let parts = [self.meshes[first], self.meshes[second]];
        // Include full containment. Positive surface distance alone can
        // describe one solid embedded entirely inside another.
        let result = spatial::interference(&parts, f64::INFINITY, 1)?;
        closed(&result)?;
        let hit = &result["hits"][0];
        let gap = if hit["kind"] == "containment" {
            0.
        } else {
            hit["distance"]
                .as_f64()
                .ok_or("clearance query returned no nearest pair")?
                * 1000.
        };
        self.gaps.insert(pair, gap);
        Ok(gap)
    }

    pub(super) fn read(&mut self, c: &Criterion, request: &Request) -> Result<f64, Fault> {
        use Metric::*;
        if c.metric == InterferencePairs {
            closed(&self.interference)?;
            return self.interference["count"]
                .as_f64()
                .ok_or_else(|| "missing contact count".into());
        }
        let selected = match &c.part {
            Some(name) => {
                let index = self.index(name)?;
                if let Some(other) = &c.other {
                    return self.gap(index, self.index(other)?);
                }
                &self.meshes[index..=index]
            }
            None => self.meshes.as_slice(),
        };
        let n = match c.metric {
            Parts => selected.len() as f64,
            Triangles => selected.iter().map(|m| m.indices.len() / 3).sum::<usize>() as f64,
            SpanXMm | SpanYMm | SpanZMm => {
                let axis = match c.metric {
                    SpanXMm => 0,
                    SpanYMm => 1,
                    _ => 2,
                };
                let b = Bounds::of(selected.iter().flat_map(|m| {
                    m.indices
                        .iter()
                        .map(|&i| m.positions[i as usize].map(f64::from))
                }));
                (b.high[axis] - b.low[axis]) * 1000.
            }
            AreaMm2 | VolumeMm3 | MassG | Cost => {
                let mut sum = 0.;
                for m in selected {
                    let shape = self
                        .geometry
                        .entry(&m.name)
                        .or_insert_with(|| spatial::inspect(m));
                    sum += if c.metric == AreaMm2 {
                        shape["areaM2"].as_f64().ok_or("missing surface area")? * 1e6
                    } else {
                        shape["volumeM3"].as_f64().ok_or_else(|| {
                            format!(
                                "volume needs a closed, consistently oriented solid for {:?}",
                                m.name
                            )
                        })? * 1e9
                    };
                }
                if matches!(c.metric, MassG | Cost) {
                    sum *= request.density_gcm3.ok_or("supply densityGcm3")? / 1000.;
                    if c.metric == Cost {
                        sum *= request.cost_per_kg.ok_or("supply costPerKg")? / 1000.;
                    }
                }
                sum
            }
            SafetyFactor | MaxDeflectionMm | PeakStressMpa | BeamMassG => {
                let reading = match c.metric {
                    SafetyFactor => &self.beam["safetyFactor"],
                    MaxDeflectionMm => &self.beam["maxDeflectionMm"],
                    PeakStressMpa => &self.beam["criticalSection"]["vonMisesMpa"],
                    _ => &self.beam["massG"],
                };
                reading
                    .as_f64()
                    .ok_or("beam result outside numeric range")?
            }
            ClearanceMm | InterferencePairs => unreachable!("validated selectors"),
        };
        if n.is_finite() {
            Ok(n)
        } else {
            Err("measurement overflow".into())
        }
    }
}

fn closed(report: &Value) -> Result<(), Fault> {
    if report["surfaceOnly"]
        .as_array()
        .is_some_and(|v| !v.is_empty())
    {
        return Err("solid clearance needs closed, consistently oriented parts".into());
    }
    Ok(())
}
