//! ISO 10303-21, AP214. Each part has its own product definition and all
//! coordinates are already in the common world frame.
#[cfg(test)]
mod tests;
use super::topology;

use crate::model::{
    math::{cross, sub, unit, V},
    Mesh,
};
use std::fmt::{self, Write};

// Use a fixed epoch for reproducible files and identical inline/disk exports.
const HEADER: &str = "ISO-10303-21;
HEADER;
FILE_DESCRIPTION(('Feta faceted geometry'),'2;1');
FILE_NAME('model.step','1970-01-01T00:00:00',(''),(''),'Feta','Feta','');
FILE_SCHEMA(('AUTOMOTIVE_DESIGN'));
ENDSEC;
DATA;
#1=APPLICATION_CONTEXT('core data for automotive mechanical design processes');
#2=APPLICATION_PROTOCOL_DEFINITION('international standard','automotive_design',2000,#1);
#3=PRODUCT_CONTEXT('',#1,'mechanical');
#4=PRODUCT_DEFINITION_CONTEXT('part definition',#1,'design');
#5=(LENGTH_UNIT() NAMED_UNIT(*) SI_UNIT(.MILLI.,.METRE.));
#6=(NAMED_UNIT(*) PLANE_ANGLE_UNIT() SI_UNIT($,.RADIAN.));
#7=(NAMED_UNIT(*) SI_UNIT($,.STERADIAN.) SOLID_ANGLE_UNIT());
#8=UNCERTAINTY_MEASURE_WITH_UNIT(LENGTH_MEASURE(1.E-7),#5,'distance_accuracy_value','');
#9=(GEOMETRIC_REPRESENTATION_CONTEXT(3) GLOBAL_UNCERTAINTY_ASSIGNED_CONTEXT((#8)) GLOBAL_UNIT_ASSIGNED_CONTEXT((#5,#6,#7)) REPRESENTATION_CONTEXT('','3D'));
#10=CARTESIAN_POINT('',(0.,0.,0.));
#11=DIRECTION('',(0.,0.,1.));
#12=DIRECTION('',(1.,0.,0.));
#13=AXIS2_PLACEMENT_3D('',#10,#11,#12);
";

pub(super) fn encode(meshes: &[&Mesh]) -> Result<Vec<u8>, String> {
    let mut file = File {
        text: HEADER.into(),
        next: 14,
    };
    for mesh in meshes {
        let part = topology::sew(mesh).map_err(|e| format!("part {:?}: {e}", mesh.name))?;
        file.part(&label(&mesh.name), part);
    }
    file.text.push_str("ENDSEC;\nEND-ISO-10303-21;\n");
    Ok(file.text.into_bytes())
}

// Part 21 strings use doubled apostrophes and reverse solidi. Escape
// non-ASCII scalars so a name can never introduce a STEP control directive.
fn label(name: &str) -> String {
    let mut out = String::new();
    for c in name.chars() {
        match c {
            '\'' | '\\' => {
                out.push(c);
                out.push(c);
            }
            ' '..='~' => out.push(c),
            _ if c as u32 <= 0xffff => write!(out, "\\X2\\{:04X}\\X0\\", c as u32).unwrap(),
            _ => write!(out, "\\X4\\{:08X}\\X0\\", c as u32).unwrap(),
        }
    }
    out
}

struct File {
    text: String,
    next: usize,
}

impl File {
    fn entity(&mut self, body: fmt::Arguments<'_>) -> usize {
        let id = self.next;
        self.next += 1;
        writeln!(self.text, "#{id}={body};").unwrap();
        id
    }

    fn vector(&mut self, kind: &str, [x, y, z]: V) -> usize {
        self.entity(format_args!("{kind}('',({x:.16E},{y:.16E},{z:.16E}))"))
    }

    fn face(&mut self, coords: [V; 3], [i, j, k]: [usize; 3]) -> usize {
        let [a, b, c] = coords;
        let ab = sub(b, a);
        let normal = self.vector(
            "DIRECTION",
            unit(cross(ab, sub(c, a))).expect("validated face"),
        );
        let reference = self.vector("DIRECTION", unit(ab).expect("validated edge"));
        let axes = self.entity(format_args!(
            "AXIS2_PLACEMENT_3D('',#{i},#{normal},#{reference})"
        ));
        let plane = self.entity(format_args!("PLANE('',#{axes})"));
        let polygon = self.entity(format_args!("POLY_LOOP('',(#{i},#{j},#{k}))"));
        let bound = self.entity(format_args!("FACE_OUTER_BOUND('',#{polygon},.T.)"));
        self.entity(format_args!("FACE_SURFACE('',(#{bound}),#{plane},.T.)"))
    }

    fn part(&mut self, name: &str, part: topology::Part) {
        let points: Vec<_> = part
            .points
            .iter()
            .map(|&p| self.vector("CARTESIAN_POINT", p))
            .collect();
        let mut items = vec![13]; // World placement.
        let mut solids = false;
        let mut surfaces = false;
        for shell in part.shells {
            let faces: Vec<_> = shell
                .faces
                .iter()
                .map(|f| {
                    self.face(
                        f.map(|i| part.points[i as usize]),
                        f.map(|i| points[i as usize]),
                    )
                })
                .collect();
            let faces = Refs(&faces);
            items.push(if shell.closed {
                solids = true;
                let id = self.entity(format_args!("CLOSED_SHELL('',({faces}))"));
                self.entity(format_args!("FACETED_BREP('{name}',#{id})"))
            } else {
                surfaces = true;
                let id = self.entity(format_args!("OPEN_SHELL('',({faces}))"));
                self.entity(format_args!("SHELL_BASED_SURFACE_MODEL('{name}',(#{id}))"))
            });
        }
        let kind = match (solids, surfaces) {
            (true, false) => "FACETED_BREP_SHAPE_REPRESENTATION",
            (false, true) => "MANIFOLD_SURFACE_SHAPE_REPRESENTATION",
            _ => "SHAPE_REPRESENTATION",
        };
        let shape = self.entity(format_args!("{kind}('',({}),#9)", Refs(&items)));
        let product = self.entity(format_args!("PRODUCT('{name}','{name}','',(#3))"));
        self.entity(format_args!(
            "PRODUCT_RELATED_PRODUCT_CATEGORY('part',$,(#{product}))"
        ));
        let formation = self.entity(format_args!(
            "PRODUCT_DEFINITION_FORMATION('','',#{product})"
        ));
        let definition = self.entity(format_args!(
            "PRODUCT_DEFINITION('design','',#{formation},#4)"
        ));
        let link = self.entity(format_args!(
            "PRODUCT_DEFINITION_SHAPE('','',#{definition})"
        ));
        self.entity(format_args!(
            "SHAPE_DEFINITION_REPRESENTATION(#{link},#{shape})"
        ));
    }
}

struct Refs<'a>(&'a [usize]);

impl fmt::Display for Refs<'_> {
    fn fmt(&self, out: &mut fmt::Formatter<'_>) -> fmt::Result {
        for (i, id) in self.0.iter().enumerate() {
            if i != 0 {
                out.write_str(if i % 8 == 0 { ",\n" } else { "," })?;
            }
            write!(out, "#{id}")?;
        }
        Ok(())
    }
}
