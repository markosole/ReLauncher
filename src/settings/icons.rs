//! Small, original 24-point outlines shared by the Settings panes.
use rune::Icon;

macro_rules! glyph {
    ($id:ident,$path:literal) => {
        pub(super) static $id: Icon = Icon {
            name: concat!("settings-",stringify!($id)),
            view: 24.,
            body: concat!(r#"<path stroke="currentColor" fill="none" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" d=""#, $path, r#""/>"#),
        };
    };
}

glyph!(
    HELP,
    "M22 12A10 10 0 1 1 2 12A10 10 0 1 1 22 12M9 9A3 3 0 1 1 13 12Q12 12 12 14M12 17V17.1"
);
glyph!(ACTIONS, "M5 3H20L13 11H20L6 22L10 13H3Z");
glyph!(SECTIONS, "M3 5H9L11 7H21V20H3ZM3 10H21");
glyph!(SHELLS, "M3 4H21V20H3ZM7 9L10 12L7 15M13 15H17");
glyph!(
    ACCESS,
    "M2 5H22V19H2ZM6 9H6.5M11 9H11.5M16 9H16.5M6 12H6.5M11 12H11.5M16 12H16.5M8 15H16"
);
glyph!(DISPLAY, "M3 4H21V17H3ZM12 17V21M8 21H16M3 13H21");
glyph!(
    SAFETY,
    "M12 2L21 6V10Q21 17 12 22Q3 17 3 10V6ZM8 12L11 15L16 9"
);
glyph!(
    DATA,
    "M4 6C4 1 20 1 20 6C20 11 4 11 4 6V18C4 23 20 23 20 18V6M4 12C4 17 20 17 20 12"
);
glyph!(GRIP, "M9 6h.5M9 12h.5M9 18h.5M15 6h.5M15 12h.5M15 18h.5");
glyph!(COPY, "M8 8H21V21H8ZM4 16H3V3H16V4");
glyph!(DOWN, "M6 9L12 15L18 9");
glyph!(UP, "M6 15L12 9L18 15");
glyph!(
    DELETE,
    "M6 6L7 21H17L18 6M4 6H20M9 6V3H15V6M10 10V17M14 10V17"
);
glyph!(
    PIN,
    "M14 3L21 10M15 4L9 8L4 9L15 20L16 15L20 9M9.5 14.5L3 21"
);
glyph!(PLUS, "M5 12H19M12 5V19");
glyph!(PLAY, "M6 4L20 12L6 20Z");
glyph!(FILE, "M5 3H14L19 8V21H5ZM14 3V8H19M9 12H15M9 16H13");
glyph!(
    LINK,
    "M9 15L15 9M12 6L14 4C18 0 24 6 20 10L18 12M6 12L4 14C0 18 6 24 10 20L12 18"
);
glyph!(
    SHORTCUT,
    "M4 16V14Q4 7 11 7H13V3L21 11L13 19V15H11Q6 15 4 20Z"
);
