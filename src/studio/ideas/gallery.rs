//! Keep the comparison readable offline, even when shared without the editable files.
use base64::{engine::general_purpose::STANDARD, Engine as _};
use feta::operations::Fault;
use serde_json::Value;
use std::{fmt::Write as _, fs, path::Path};

const HEAD: &str = r#"<!doctype html>
<html lang="en">
<head>
<meta charset="utf-8">
<meta name="viewport" content="width=device-width, initial-scale=1">
<meta http-equiv="Content-Security-Policy" content="default-src 'none'; img-src data:; style-src 'unsafe-inline'; base-uri 'none'">
<title>Feta · Ideas</title>
<style>
:root {
  --ink:#172b2d; --muted:#536365; --line:#c9d0c9; --accent:#006758;
  background:#fafaf7; color:var(--ink); font:15px/1.48 system-ui,sans-serif;
}
* { box-sizing:border-box }
body { margin:auto; max-width:min(1540px,calc(480px * var(--columns))); padding:24px clamp(18px,4vw,58px) 40px; overflow-wrap:anywhere }
header, header strong, .label, nav { display:flex; align-items:center; gap:10px }
header { justify-content:space-between; padding-bottom:18px; border-bottom:1px solid var(--line) }
header strong { font-size:19px; letter-spacing:-.035em }
svg, .label { color:var(--accent) }
h1 { font-size:clamp(24px,2.6vw,38px); max-width:58ch; line-height:1.2; letter-spacing:-.036em; font-weight:540; margin:26px 0 36px }
main { display:grid; grid-template-columns:repeat(var(--columns),minmax(0,1fr)); gap:12px clamp(20px,2.4vw,36px) }
article { grid-row:span 6; display:grid; grid-template-rows:subgrid; min-width:0; align-items:start }
.label, small, footer { font:12px/1.5 ui-monospace,monospace; color:var(--muted) }
.label { font-weight:bold; text-transform:uppercase; letter-spacing:.08em; border-top:2px solid currentColor; padding-top:10px; color:var(--accent) }
.label span { border-right:1px solid var(--line); padding-right:10px }
figure { margin:0; aspect-ratio:1; background:#eeefe9; border-radius:5px; display:grid; place-items:center }
img { width:100%; height:auto; padding:4% }
h2, p { margin:0 }
h2 { font-size:clamp(20px,1.65vw,26px); line-height:1.2; font-weight:620; letter-spacing:-.025em; padding-top:5px }
.trade { color:var(--muted) }
.trade strong { color:var(--ink); font-size:.9em; margin-right:6px }
nav { margin-top:8px; gap:6px }
a { color:var(--accent); font-size:13px; font-weight:600; flex:1; text-align:center; text-decoration:none; padding:10px 0; border:1px solid var(--line); border-radius:4px }
a::after { content:" ↓" }
a:hover, a:focus-visible { background:var(--accent); color:white }
a:focus-visible { outline:2px solid var(--ink); outline-offset:3px }
.failed .label, .failed figure { color:#973d20 }
.failed figure { background:#f6ede7; font-weight:600 }
.failed p { grid-row:span 4; white-space:pre-wrap }
footer { margin-top:32px; border-top:1px solid var(--line); padding-top:14px }
@media(max-width:1120px) { .n4 main { --columns:2 } }
@media(max-width:860px) { .n3 main { --columns:2 } }
@media(max-width:620px) {
  body { max-width:510px; padding-top:15px }
  body main { --columns:1 !important }
  h1 { margin:20px 0 24px }
}
@media(max-width:1120px) { article { margin-bottom:16px } }
@media print {
  body { padding:0 }
  main { --columns:2 !important }
  article { break-inside:avoid }
  nav { display:none }
}
</style>
</head>
"#;

fn text(value: &Value) -> String {
    value
        .as_str()
        .unwrap_or_default()
        .replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
        .replace('\'', "&#39;")
}

pub(super) fn write(root: &Path, report: &Value) -> Result<(), Fault> {
    let ideas = report["ideas"].as_array().ok_or("missing ideas")?;
    let count = ideas.len();
    let ready = ideas
        .iter()
        .filter(|idea| idea["status"] == "ready")
        .count();
    let brief = text(&report["brief"]);
    let mut html = String::from(HEAD);
    writeln!(html, r#"<body class="n{count}" style="--columns:{count}">
<header>
<strong><svg aria-hidden="true" width="27" height="30" viewBox="0 0 27 30" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linejoin="round">
<path d="M13.5 1 26 8v14l-12.5 7L1 22V8zM1 8l12.5 7L26 8M13.5 15v14M7.25 4.5l12.5 7v7"/>
</svg>Feta · Ideas</strong>
<small>{ready} of {count} ready</small>
</header>
<h1>{brief}</h1>
<main>"#).unwrap();
    for idea in ideas {
        // Only the numbered directories created by Feta may supply files or links.
        let id = idea["id"].as_str().ok_or("missing idea ID")?;
        if id.len() != 2 || !id.bytes().all(|b| b.is_ascii_digit()) {
            return Err("invalid idea ID".into());
        }
        let direction = text(&idea["direction"]);
        let label = format!(r#"<div class="label"><span>{id}</span>{direction}</div>"#);
        if idea["status"] != "ready" {
            let error = text(&idea["error"]);
            writeln!(
                html,
                r#"<article class="failed">{label}
<figure>Prototype unavailable</figure>
<p>{error}</p></article>"#
            )
            .unwrap();
            continue;
        }

        let preview = STANDARD.encode(fs::read(root.join(id).join("preview.png"))?);
        let title = text(&idea["title"]);
        let concept = text(&idea["concept"]);
        let tradeoff = text(&idea["tradeoff"]);
        let parts = idea["parts"].as_u64().unwrap_or_default();
        let triangles = idea["triangles"].as_u64().unwrap_or_default();
        let unit = if parts == 1 { "part" } else { "parts" };
        writeln!(html, r#"<article>{label}
<figure><img alt="{title} prototype" width="512" height="512" src="data:image/png;base64,{preview}"></figure>
<h2>{title}</h2>
<p>{concept}</p>
<p class="trade"><strong>Trade-off</strong> {tradeoff}</p>
<div>
<small>{parts} {unit} · {triangles} triangles</small>
<nav aria-label="Download {title}">
<a download="{id}-model.glb" href="{id}/model.glb" aria-label="Download {title} model as GLB">GLB</a>
<a download="{id}-scene.json" href="{id}/scene.json" aria-label="Download {title} editable scene as JSON">JSON</a>
<a download="{id}-preview.png" href="{id}/preview.png" aria-label="Download {title} preview as PNG">PNG</a>
</nav>
</div>
</article>"#).unwrap();
    }
    html.push_str("</main>\n<footer>Early prototypes · Check dimensions and fit before fabrication.</footer>\n</body>\n</html>\n");
    fs::write(root.join("index.html"), html)?;
    Ok(())
}
