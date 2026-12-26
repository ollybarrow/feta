//! Complementary edge slots in a grid of perpendicular boards. Reuse
//! the dado cutter with the tool running through the board thickness.
mod revision;
mod schema;
pub(in crate::operations::modelling) use schema::descriptor;

use super::{
    arg, candidate, check, index, normal, optional, profile::outward, Bounds, Cut, Edit, Layout,
    Result, Session, Shape,
};
use serde_json::{json, Value};

struct Grid {
    groups: [Vec<usize>; 2],
    axes: [usize; 2],
    mm: f64,
    web: f64,
}

impl Layout {
    fn slotted(&self, stock: &Shape, web: f64) -> Result<Shape> {
        // Cut edges follow actual mesh positions. Retain the authored
        // stock gauge so the panels can still share one cutting sheet.
        let k = self.run;
        let (base, thickness) = match stock {
            Shape::Box { center, size } => (center[k] - size[k] * 0.5, size[k]),
            Shape::ProfileExtrusion(s) => (s.origin[k], s.distance),
            _ => return Err("expected a grid board".into()),
        };
        let Shape::ProfileExtrusion(mut panel) = self.profile(web)? else {
            return Err("expected an editable slot profile".into());
        };
        panel.origin[k] = base;
        panel.distance = thickness;
        Ok(Shape::ProfileExtrusion(panel))
    }
}

impl Grid {
    fn read(edit: &Edit, args: &Value) -> Result<Self> {
        let parts = &edit.selected;
        let names: Vec<&str> = arg(args, "fromParts")?;
        let mm: f64 = arg(args, "clearanceMm")?;
        let web: f64 = optional(args, "minWebMm", 1.)?;
        if args.get("parts").is_none()
            || !(1..=12).contains(&parts.len())
            || !(1..=12).contains(&names.len())
            || parts.len() * names.len() > 36
        {
            return Err("select two groups of 1-12 boards with at most 36 crossings".into());
        }
        if !(0.01..=10.).contains(&mm) || web <= 0. {
            return Err("expected clearanceMm 0.01-10 and positive minWebMm".into());
        }
        let mut mates = Vec::new();
        for name in names {
            let i = index(&edit.scene, name)?;
            if parts.contains(&i) || mates.contains(&i) {
                return Err("provide distinct boards in both groups".into());
            }
            mates.push(i);
        }
        let groups = [parts.clone(), mates];
        let mut axes = [0; 2];
        for (axis, group) in axes.iter_mut().zip(&groups) {
            *axis = normal(&edit.scene.parts[group[0]].shape)?;
            for &i in group {
                let part = &edit.scene.parts[i];
                if normal(&part.shape)? != *axis {
                    return Err(format!("expected parallel boards, check {:?}", part.name).into());
                }
                if args.get("move").is_none() && !matches!(part.shape, Shape::Box { .. }) {
                    return Err("initial cross laps need uncut rectangular box stock".into());
                }
            }
        }
        if axes[0] == axes[1] {
            return Err("the two groups must be perpendicular".into());
        }
        Ok(Self {
            groups,
            axes,
            mm,
            web,
        })
    }

    fn layouts(&self, bounds: &[Bounds]) -> Result<Vec<Layout>> {
        let k = 3 - self.axes[0] - self.axes[1];
        let mut layouts = Vec::new();
        // Both ends are generated here. Preserve their f32 positions at
        // export, rounding outwards from the opposite board on each cheek.
        let gap = self.mm / 1000. + 1e-9;
        for side in 0..2 {
            let high = side == 0;
            let width = self.axes[1 - side];
            for &target in &self.groups[side] {
                let stock = bounds[target];
                let mut cuts = Vec::new();
                for &source in &self.groups[1 - side] {
                    let mate = bounds[source];
                    let lo = stock.low[k].max(mate.low[k]);
                    let hi = stock.high[k].min(mate.high[k]);
                    let mid = (lo + hi) * 0.5;
                    let floor = outward(mid, mid, if high { -gap } else { gap } * 0.5)?;
                    if (floor - lo).min(hi - floor) * 1000. < self.web {
                        return Err("not enough shared depth to engage both boards".into());
                    }
                    let a = mate.low[width];
                    let b = mate.high[width];
                    cuts.push(Cut {
                        source,
                        high,
                        floor,
                        face: if high { stock.high[k] } else { stock.low[k] },
                        start: outward(a, a, -gap)?,
                        end: outward(b, b, gap)?,
                        remaining: if high {
                            floor - stock.low[k]
                        } else {
                            stock.high[k] - floor
                        },
                    });
                }
                layouts.push(Layout {
                    target,
                    stock,
                    thickness: k,
                    width,
                    run: self.axes[side],
                    cuts,
                });
            }
        }
        Ok(layouts)
    }
}

pub(in crate::operations::modelling) fn solve(
    mut edit: Edit<'_>,
    args: &Value,
) -> Result<(Value, Session)> {
    let grid = Grid::read(&edit, args)?;
    let layouts = if args.get("move").is_some() {
        grid.shift(&mut edit, arg(args, "move")?)?
    } else {
        grid.layouts(&edit.bounds)?
    };
    for layout in &layouts {
        let part = &mut edit.scene.parts[layout.target];
        part.shape = layout.slotted(&part.shape, grid.web)?;
        part.material
            .get_or_insert_with(Default::default)
            .keep_positions = true;
    }
    let (scene, checked) = candidate(edit.scene)?;
    let reports = check::measure(&checked.meshes(), &layouts, &[], grid.mm)?;
    Ok((
        json!({"scene":scene,"bakedParts":[],"crossLaps":reports}),
        checked,
    ))
}
