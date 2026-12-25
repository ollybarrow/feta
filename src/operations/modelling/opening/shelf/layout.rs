use super::{
    arg, index, name, normal, optional, positive, Bounds, Edit, Result, Shape, Value, SIDES, V,
};
use std::f64::consts::PI;

pub(super) struct Bore {
    pub shelf: usize,
    pub center: V,
    pub floor: V,
    pub direction: f64,
    pub offset: f64,
    pub pin: Option<String>,
}

pub(super) struct Pattern {
    pub axis: usize,
    pub panels: [usize; 2],
    pub shelves: Vec<usize>,
    pub offsets: Vec<f64>,
    pub rows: [Vec<Bore>; 2],
    pub radius: f64,
    pub clearance: f64,
    pub rim: f64,
    pub depth: f64,
    pub projection: f64,
    inset: f64,
    web: f64,
}

fn thickness(edit: &Edit, i: usize) -> Result<usize> {
    let part = &edit.scene.parts[i];
    if !matches!(part.shape, Shape::Box { .. }) {
        return Err(format!("expected box stock for {:?}", part.name).into());
    }
    normal(&part.shape)
}

impl Pattern {
    pub fn new(edit: &Edit, args: &Value) -> Result<Self> {
        let mut panels: [usize; 2] = edit
            .selected
            .as_slice()
            .try_into()
            .map_err(|_| "select two opposing side panels")?;
        let k = thickness(edit, panels[0])?;
        if args.get("parts").is_none() || k == 1 || thickness(edit, panels[1])? != k {
            return Err("expected two parallel upright side panels".into());
        }
        panels.sort_by(|&a, &b| edit.bounds[a].low[k].total_cmp(&edit.bounds[b].low[k]));
        let names: Vec<&str> = arg(args, "fromParts")?;
        let mut shelves = vec![];
        for name in names {
            let i = index(&edit.scene, name)?;
            if shelves.contains(&i) || thickness(edit, i)? != 1 {
                return Err("expected distinct horizontal shelves".into());
            }
            shelves.push(i);
        }
        let offsets: Vec<f64> = arg(args, "offsetsMm")?;
        if !(1..=4).contains(&shelves.len())
            || !(1..=8).contains(&offsets.len())
            || shelves.len() * offsets.len() > 16
            || !offsets.contains(&0.)
        {
            return Err(
                "use 1-4 shelves, 1-8 offsets including zero and at most 16 shelf-level pairs"
                    .into(),
            );
        }
        let mm = |key| positive(arg(args, key)?).map(|x| x / 1000.);
        let radius = mm("pinDiameterMm")? / 2.;
        let clearance = mm("clearanceMm")?;
        let prefix = name(args, "prefix")?;
        if !(0.0005..=0.01).contains(&radius)
            || !(0.00001..=0.002).contains(&clearance)
            || prefix.len() > 125
        {
            return Err(
                "expected 1-20 mm pins, 0.01-2 mm clearance and a short name prefix".into(),
            );
        }
        // Circumscribe the nominal bore, allowing 1 micron for position rounding.
        let mut pattern = Self {
            axis: k,
            panels,
            shelves,
            offsets,
            rows: Default::default(),
            radius,
            clearance,
            rim: (radius + clearance + 1e-6) / (PI / SIDES as f64).cos(),
            depth: mm("depthMm")?,
            projection: mm("projectionMm")?,
            inset: mm("insetMm")?,
            web: positive(optional(args, "minWebMm", 2.)?)? / 1000.,
        };
        pattern.place(edit, prefix)?;
        // A flush or buried fitting can miss the shelf envelope but still
        // lie in the drill path. Check the full cut, including spare holes.
        for bore in pattern.rows.iter().flatten() {
            let mut cut = Bounds::of([bore.center, bore.floor]);
            for axis in [1, 2 - k] {
                cut.low[axis] -= pattern.rim;
                cut.high[axis] += pattern.rim;
            }
            for (i, b) in edit.bounds.iter().enumerate() {
                if !panels.contains(&i)
                    && (0..3).all(|a| cut.low[a] < b.high[a] && b.low[a] < cut.high[a])
                {
                    return Err(
                        format!("drill path blocked by {:?}", edit.scene.parts[i].name).into(),
                    );
                }
            }
        }
        Ok(pattern)
    }

    fn place(&mut self, edit: &Edit, prefix: &str) -> Result<()> {
        let (k, d) = (self.axis, 2 - self.axis);
        let [left, right] = self.panels.map(|i| edit.bounds[i]);
        let span = right.low[k] - left.high[k];
        if span <= 2. * self.projection {
            return Err("opposed pins need room between the side panels".into());
        }
        let mut levels = Vec::<(usize, Bounds)>::new();
        for (n, &i) in self.shelves.iter().enumerate() {
            let stock = edit.bounds[i];
            let front = stock.low[d] + self.inset;
            let rear = stock.high[d] - self.inset;
            if self.inset <= self.radius || front >= rear {
                return Err("pin rows must fit under both ends of the shelf".into());
            }
            for &offset in &self.offsets {
                // Test the shelf and support envelope at each discrete position.
                let mut level = stock;
                level.low[1] += offset / 1000. - 2. * self.radius;
                level.high[1] += offset / 1000.;
                level.low[k] = left.high[k];
                level.high[k] = right.low[k];
                let hits = |b: &Bounds| {
                    (0..3).all(|a| level.low[a] < b.high[a] && b.low[a] < level.high[a])
                };
                if levels.iter().any(|(other, b)| *other != i && hits(b))
                    || edit.bounds.iter().enumerate().any(|(j, b)| {
                        !self.panels.contains(&j) && !self.shelves.contains(&j) && hits(b)
                    })
                {
                    return Err(format!("blocked shelf position at offset {offset} mm").into());
                }
                levels.push((i, level));
                for (side, b) in [left, right].into_iter().enumerate() {
                    let high = side == 0;
                    let (sign, face, gap) = if high {
                        (1., b.high[k], stock.low[k] - b.high[k])
                    } else {
                        (-1., b.low[k], b.low[k] - stock.high[k])
                    };
                    if gap < 0. || self.projection - gap <= 0.00005 {
                        return Err("shelf must fit between panels and bear on both pins".into());
                    }
                    if b.high[k] - b.low[k] < self.web + self.depth || level.high[1] > b.high[1] {
                        return Err("insufficient stock for hole depth or shelf height".into());
                    }
                    for (j, z) in [front, rear].into_iter().enumerate() {
                        let mut p = [0., level.low[1] + self.radius, 0.];
                        p[d] = z;
                        p[k] = face;
                        let row = &mut self.rows[side];
                        if [1, d]
                            .iter()
                            .any(|&a| (p[a] - b.low[a]).min(b.high[a] - p[a]) < self.rim + self.web)
                            || row.iter().any(|q| {
                                (p[1] - q.center[1]).hypot(p[d] - q.center[d])
                                    < 2. * self.rim + self.web
                            })
                        {
                            return Err("insufficient web around shelf pin holes".into());
                        }
                        let mut floor = p;
                        floor[k] -= sign * self.depth;
                        let pin = (offset == 0.)
                            .then(|| format!("{prefix} {}", 4 * n + 2 * side + j + 1));
                        row.push(Bore {
                            shelf: i,
                            center: p,
                            floor,
                            direction: sign,
                            offset,
                            pin,
                        });
                    }
                }
            }
        }
        Ok(())
    }
}
