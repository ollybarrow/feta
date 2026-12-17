//! The scripts share one scope in the standalone HTML document.

pub(super) const HTML: &str = concat!(
    include_str!("viewer/head.html"),
    "<style>\n",
    include_str!("viewer/style.css"),
    "</style>\n</head>\n",
    include_str!("viewer/layout.html"),
    "<script>\n",
    include_str!("viewer/sections.js"),
    "\n",
    include_str!("viewer/canvas.js"),
    "\n",
    include_str!("viewer/controls.js"),
    include_str!("viewer/orbit.js"),
    "</script>\n</body>\n</html>\n",
);
