//! The scripts share one scope in the standalone HTML document.

pub(super) const HTML: &str = concat!(
    include_str!("viewer/head.html"),
    "<style>\n",
    include_str!("viewer/style.css"),
    "</style>\n</head>\n",
    include_str!("viewer/layout.html"),
    "<script>\n",
    include_str!("viewer/harness.js"),
    include_str!("viewer/details.js"),
    "\n",
    include_str!("viewer/clearance.js"),
    include_str!("viewer/camera.js"),
    include_str!("viewer/drawing.js"),
    include_str!("viewer/controls.js"),
    "</script>\n</body>\n</html>\n",
);
