//! Render only escaped text and generated local links. No network or JS needed.
use super::{layout::Sheet, Item, Plan};
use std::fmt::Write;

fn escape(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

pub(super) fn html(plan: &Plan, items: &[Item], sheets: &[Sheet]) -> String {
    let title = escape(&plan.title);
    let css = include_str!("style.css");
    let mut out = format!(
        r##"<!doctype html>
<html lang="en"><meta charset="utf-8"><meta name="viewport" content="width=device-width, initial-scale=1">
<title>{title} · Assembly guide</title><style>{css}</style>
<header id="top"><p>ASSEMBLY GUIDE</p><h1>{title}</h1>
<nav><a href="guide.pdf">Printable PDF</a><a href="instructions.txt">Written instructions</a></nav>
</header><main><section><div><h2>Parts and tools</h2>
<table><thead><tr><th>ID</th><th>Item</th><th>Qty</th><th>Steps</th></tr></thead><tbody>"##
    );
    for it in items {
        let name = escape(&it.item);
        let detail = escape(&it.detail);
        write!(out,"<tr><td><b>{}</b></td><th scope=\"row\">{name}<small>{detail}</small></th><td>{}</td><td>",it.id,it.quantity).unwrap();
        for &n in &it.steps {
            write!(out, r##"<a href="#step-{n}">{n}</a> "##).unwrap();
        }
        out.push_str("</td></tr>");
    }
    out.push_str("</tbody></table></div><div>");
    pictures(
        &mut out,
        sheets,
        None,
        "Illustrated inventory with part letters and quantities",
    );
    out.push_str("</div></section>");
    for (i, step) in plan.steps.iter().enumerate() {
        let n = i + 1;
        let title = escape(&step.title);
        write!(
            out,
            r#"<section id="step-{n}"><div><p>STEP {n} / {}</p><h2>{title}</h2>"#,
            plan.steps.len()
        )
        .unwrap();
        if let Some(w) = &step.warning {
            write!(out, "<aside>{}</aside>", escape(w)).unwrap();
        }
        if !step.tools.is_empty() {
            write!(out, "<h3>Tools</h3>{}", escape(&step.tools.join(", "))).unwrap();
        }
        out.push_str("<ol>");
        for panel in &step.panels {
            write!(out, "<li>{}</li>", escape(&panel.caption)).unwrap();
        }
        out.push_str(r##"</ol><a href="#top">Back to inventory</a></div><div>"##);
        pictures(&mut out, sheets, Some(n), &format!("Step {n}. {title}"));
        out.push_str("</div></section>");
    }
    out.push_str("</main></html>");
    out
}

fn pictures(out: &mut String, sheets: &[Sheet], step: Option<usize>, alt: &str) {
    for (i, sheet) in sheets.iter().filter(|s| s.step == step).enumerate() {
        let file = &sheet.name;
        let h = sheet.height;
        write!(out,r#"<a href="{file}"><img src="{file}" width="1200" height="{h}" alt="{alt}, sheet {}"></a>"#,i+1).unwrap();
    }
}
