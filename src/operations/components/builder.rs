use super::{json, Value};

pub(super) struct Part {
    pub(super) parameters: Value,
    pub(super) constraints: Vec<Value>,
    pub(super) features: Vec<Value>,
    pub(super) outputs: Vec<String>,
}

pub(super) fn add(a: impl Into<Value>, b: impl Into<Value>) -> Value {
    json!({"$add":[a.into(),b.into()]})
}

pub(super) fn sub(a: impl Into<Value>, b: impl Into<Value>) -> Value {
    json!({"$sub":[a.into(),b.into()]})
}

pub(super) fn scale(a: impl Into<Value>, factor: f64) -> Value {
    json!({"$mul":[a.into(),factor]})
}

pub(super) fn half(a: impl Into<Value>) -> Value {
    scale(a, 0.5)
}

impl Part {
    pub(super) fn less(&mut self, label: &str, left: impl Into<Value>, right: impl Into<Value>) {
        self.constraints
            .push(json!({"label":label,"left":left.into(),"op":"<","right":right.into()}));
    }

    pub(super) fn derive(&mut self, key: &str, expression: Value) {
        self.parameters[key] = expression;
    }

    pub(super) fn feature(&mut self, f: Value) {
        self.features.push(f);
    }

    pub(super) fn cylinder(
        &mut self,
        id: &str,
        diameter: impl Into<Value>,
        y: impl Into<Value>,
        length: impl Into<Value>,
    ) {
        self.feature(
            json!({"id":id,"op":"cylinder","axis":"y","origin_mm":[0,y.into(),0],
            "radius_mm":half(diameter),"height_mm":length.into()}),
        );
    }

    pub(super) fn block(&mut self, id: &str, size: Value, center: Value) {
        self.feature(json!({"id":id,"op":"box","size_mm":size,"center_mm":center}));
    }

    pub(super) fn hole(
        &mut self,
        id: &str,
        target: &str,
        axis: &str,
        center: Value,
        diameter: &str,
    ) {
        self.feature(json!({"id":id,"op":"hole","target":target,"axis":axis,
            "center_mm":center,"diameter_mm":diameter}));
    }

    pub(super) fn cut(&mut self, id: &str, target: &str, tool: &str) {
        self.feature(json!({"id":id,"op":"subtract","target":target,"tool":tool}));
    }

    pub(super) fn join(&mut self, id: &str, target: &str, tool: &str) {
        self.feature(json!({"id":id,"op":"union","target":target,"tool":tool}));
    }

    pub(super) fn pattern(&mut self, id: &str, target: &str) {
        self.feature(
            json!({"id":id,"op":"circular_pattern","axis":"y","count":"$count","target":target}),
        );
    }

    // Radius and axial height in the XY plane, revolved about Y.
    pub(super) fn turn(&mut self, id: &str, points: Value) {
        let sketch = format!("{id}_section");
        self.feature(json!({"id":sketch,"op":"sketch","plane":"xy",
            "profile":{"type":"polygon","points_mm":points}}));
        self.feature(json!({"id":id,"op":"revolve","sketch":sketch,"axis":"v"}));
    }

    pub(super) fn chord(&mut self, diameter: &str) {
        self.derive(
            "pitch_chord_mm",
            json!({"$mul":[diameter,{"$sin":[{"$rad":[{"$div":[180,"$count"]}]}]}]}),
        );
    }
}
