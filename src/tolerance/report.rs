use serde_json::Value;

pub fn csv(report: &Value) -> String {
    let mut out = String::from(concat!(
        "Category,Name,Type,Nominal (mm),Minimum (mm),Maximum (mm),Source (mm),Geometry (mm),",
        "Part,Actual,Lower limit (mm),Upper limit (mm),Suggested drill (mm),Pass,Issues\r\n"
    ));
    let mut row = |category: &str, name: &str, value: &Value| {
        let numeric = |field: &str| {
            value[field]
                .as_f64()
                .map(|v| {
                    format!("{v:.9}")
                        .trim_end_matches('0')
                        .trim_end_matches('.')
                        .to_owned()
                })
                .unwrap_or_default()
        };
        let issue = value["issues"]
            .as_array()
            .map(|v| {
                v.iter()
                    .filter_map(Value::as_str)
                    .collect::<Vec<_>>()
                    .join(" / ")
            })
            .unwrap_or_default();
        let kind = value["kind"]
            .as_str()
            .or_else(|| value["feature"].as_str())
            .unwrap_or("literal");
        let safe = |label: &str| {
            let prefix = if label.trim_start().starts_with(['=', '+', '-', '@']) {
                "'"
            } else {
                ""
            };
            format!("\"{prefix}{}\"", label.replace('"', "\"\""))
        };
        out.push_str(
            &[
                category.into(),
                safe(name),
                kind.into(),
                numeric("nominal_mm"),
                numeric("min_mm"),
                numeric("max_mm"),
                numeric("source_mm"),
                numeric("geometry_mm"),
                safe(value["part"].as_str().unwrap_or_default()),
                safe(value["actual"].as_str().unwrap_or_default()),
                numeric(if category == "fit" {
                    "min_clearance_mm"
                } else {
                    "lower_limit_mm"
                }),
                numeric(if category == "fit" {
                    "max_clearance_mm"
                } else {
                    "upper_limit_mm"
                }),
                numeric("suggested_drill_mm"),
                value["pass"]
                    .as_bool()
                    .map(|b| b.to_string())
                    .unwrap_or_default(),
                safe(&issue),
            ]
            .join(","),
        );
        out.push_str("\r\n");
    };
    if let Some(map) = report["dimensions"].as_object() {
        for (name, d) in map {
            row("dimension", name, d)
        }
    }
    if let Some(checks) = report["results"].as_array() {
        for check in checks {
            let category = if check["kind"] == "stack" {
                "stack"
            } else {
                "fit"
            };
            row(category, check["name"].as_str().unwrap_or_default(), check);
        }
    }
    out
}
