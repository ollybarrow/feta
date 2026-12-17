//! The scripts share one scope in the standalone HTML document.

pub(super) const HTML: &str = concat!(
    include_str!("viewer/head.html"),
    "<style>\n",
    include_str!("viewer/style.css"),
    "</style>\n</head>\n",
    include_str!("viewer/layout.html"),
    "<script>\n",
    include_str!("viewer/viewport.js"),
    "\n",
    include_str!("viewer/toolpaths.js"),
    include_str!("viewer/playback.js"),
    "</script>\n</body>\n</html>\n",
);
