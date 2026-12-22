//! The scripts share one scope in the standalone HTML document.

pub(super) const HTML: &str = concat!(
    include_str!("viewer/head.html"),
    "<style>\n",
    include_str!("viewer/style.css"),
    include_str!("viewer/present.css"),
    "</style>\n</head>\n",
    include_str!("viewer/layout.html"),
    include_str!("viewer/present.html"),
    "<script>\n",
    include_str!("viewer/playback.js"),
    "\n",
    include_str!("viewer/outline.js"),
    "\n",
    include_str!("viewer/renderer.js"),
    "\n",
    include_str!("viewer/present.js"),
    "\n",
    include_str!("viewer/edit.js"),
    "\n",
    include_str!("viewer/controls.js"),
    "</script>\n</body>\n</html>\n",
);
