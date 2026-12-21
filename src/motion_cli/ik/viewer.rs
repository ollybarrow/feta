//! A self-contained view of the requested path and measured poses.
use serde_json::Value;

const TEMPLATE: &str = concat!(
    include_str!("viewer/head.html"),
    "<style>",
    include_str!("viewer/style.css"),
    "</style></head>",
    include_str!("viewer/body.html"),
    "<script>\n'use strict';\n",
    include_str!("../../video_cli/director/geometry.js"),
    "\n",
    include_str!("../../video_cli/director/render.js"),
    "\n",
    include_str!("../editor/kinematics.js"),
    "\n",
    include_str!("viewer/orientation.js"),
    "\n",
    include_str!("viewer/stage.js"),
    "\n",
    include_str!("viewer/trails.js"),
    "\n",
    include_str!("viewer/chart.js"),
    "\n",
    include_str!("viewer/review.js"),
    "\n</script></body></html>",
);

pub(super) fn page(project: &Value) -> Result<Vec<u8>, String> {
    const SLOT: &str = "__FETA_IK__";
    let data = serde_json::to_string(project)
        .map_err(|e| e.to_string())?
        .replace('<', "\\u003c");
    if TEMPLATE.len() - SLOT.len() + data.len() > 64 << 20 {
        return Err("motion review exceeds 64 MiB. Use a smaller source or plan".into());
    }
    Ok(TEMPLATE.replacen(SLOT, &data, 1).into_bytes())
}
