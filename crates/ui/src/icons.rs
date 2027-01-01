//! The icons of the app, from [Lucide](https://lucide.dev) 1.96.0. Their license is in `icons/LICENSE`.

use rune::Icon;

/// An icon of Lucide by its name there, with the shapes in its file.
macro_rules! lucide {
    ($name:literal, $shapes:literal) => {
        Icon {
            name: concat!("lucide-", $name),
            view: 24.0,
            body: concat!(
                r#"<g stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" fill="none">"#,
                $shapes,
                "</g>"
            ),
        }
    };
}

/// Opens the settings.
pub(crate) static SETTINGS: Icon = lucide!(
    "settings",
    r#"<path d="M9.671 4.136a2.34 2.34 0 0 1 4.659 0 2.34 2.34 0 0 0 3.319 1.915 2.34 2.34 0 0 1 2.33 4.033 2.34 2.34 0 0 0 0 3.831 2.34 2.34 0 0 1-2.33 4.033 2.34 2.34 0 0 0-3.319 1.915 2.34 2.34 0 0 1-4.659 0 2.34 2.34 0 0 0-3.32-1.915 2.34 2.34 0 0 1-2.33-4.033 2.34 2.34 0 0 0 0-3.831A2.34 2.34 0 0 1 6.35 6.051a2.34 2.34 0 0 0 3.319-1.915"/><circle cx="12" cy="12" r="3"/>"#
);

/// Opens a file.
pub(crate) static OPEN: Icon = lucide!(
    "folder-open",
    r#"<path d="m6 14 1.5-2.9A2 2 0 0 1 9.24 10H20a2 2 0 0 1 1.94 2.5l-1.54 6a2 2 0 0 1-1.95 1.5H4a2 2 0 0 1-2-2V5a2 2 0 0 1 2-2h3.9a2 2 0 0 1 1.69.9l.81 1.2a2 2 0 0 0 1.67.9H18a2 2 0 0 1 2 2v2"/>"#
);

/// Closes a file.
pub(crate) static CLOSE: Icon = lucide!("x", r#"<path d="M18 6 6 18"/><path d="m6 6 12 12"/>"#);

/// Makes the first box of a flowchart.
pub(crate) static NEW_BOX: Icon = lucide!(
    "circle-plus",
    r#"<circle cx="12" cy="12" r="10"/><path d="M8 12h8"/><path d="M12 8v8"/>"#
);

/// Hides the panel.
pub(crate) static CHEVRON_LEFT: Icon = lucide!("chevron-left", r#"<path d="m15 18-6-6 6-6"/>"#);

/// Shows the panel.
pub(crate) static CHEVRON_RIGHT: Icon = lucide!("chevron-right", r#"<path d="m9 18 6-6-6-6"/>"#);

/// Opens the list of the button beside it.
pub(crate) static LIST: Icon = lucide!("chevron-down", r#"<path d="m6 9 6 6 6-6"/>"#);

/// Read mode.
pub(crate) static READ: Icon = lucide!(
    "book-open-check",
    r#"<path d="M12 5v16"/><path d="m16 12 2 2 4-4"/><path d="M22 6V5a2 2 0 0 0-1.999-2L16 3.002A5 5 0 0 0 12 5a5 5 0 0 0-4-2H4a2 2 0 0 0-2 2v12a2 2 0 0 0 1.999 2H8a5 5 0 0 1 4 2 5 5 0 0 1 4-2h4.001A2 2 0 0 0 22 17v-1.344"/>"#
);

/// Edit mode.
pub(crate) static EDIT: Icon = lucide!(
    "square-pen",
    r#"<path d="M12 3H5a2 2 0 0 0-2 2v14a2 2 0 0 0 2 2h14a2 2 0 0 0 2-2v-7"/><path d="M18.375 2.625a1 1 0 0 1 3 3l-9.013 9.014a2 2 0 0 1-.853.505l-2.873.84a.5.5 0 0 1-.62-.62l.84-2.873a2 2 0 0 1 .506-.852z"/>"#
);

/// Source Edit mode.
pub(crate) static SOURCE: Icon = lucide!(
    "square-text",
    r#"<rect width="18" height="18" x="3" y="3" rx="2"/><path d="M7 8h8"/><path d="M7 12h10"/><path d="M7 16h6"/>"#
);

/// Undo.
pub(crate) static UNDO: Icon = lucide!(
    "undo-2",
    r#"<path d="M9 14 4 9l5-5"/><path d="M4 9h10.5a5.5 5.5 0 0 1 5.5 5.5 5.5 5.5 0 0 1-5.5 5.5H11"/>"#
);

/// Redo.
pub(crate) static REDO: Icon = lucide!(
    "redo-2",
    r#"<path d="m15 14 5-5-5-5"/><path d="M20 9H9.5A5.5 5.5 0 0 0 4 14.5 5.5 5.5 0 0 0 9.5 20H13"/>"#
);

/// All commands, in a narrow toolbar.
pub(crate) static FORMAT: Icon = lucide!(
    "type",
    r#"<path d="M12 4v16"/><path d="M4 7V5a1 1 0 0 1 1-1h14a1 1 0 0 1 1 1v2"/><path d="M9 20h6"/>"#
);

/// Bold.
pub(crate) static BOLD: Icon = lucide!(
    "bold",
    r#"<path d="M6 12h9a4 4 0 0 1 0 8H7a1 1 0 0 1-1-1V5a1 1 0 0 1 1-1h7a4 4 0 0 1 0 8"/>"#
);

/// Italic.
pub(crate) static ITALIC: Icon = lucide!(
    "italic",
    r#"<line x1="19" x2="10" y1="4" y2="4"/><line x1="14" x2="5" y1="20" y2="20"/><line x1="15" x2="9" y1="4" y2="20"/>"#
);

/// Strikethrough.
pub(crate) static STRIKETHROUGH: Icon = lucide!(
    "strikethrough",
    r#"<path d="M16 4H9a3 3 0 0 0-2.83 4"/><path d="M14 12a4 4 0 0 1 0 8H6"/><line x1="4" x2="20" y1="12" y2="12"/>"#
);

/// Inline code.
pub(crate) static CODE: Icon = lucide!(
    "code",
    r#"<path d="m16 18 6-6-6-6"/><path d="m8 6-6 6 6 6"/>"#
);

/// Link.
pub(crate) static LINK: Icon = lucide!(
    "link",
    r#"<path d="m11 6 1.5-1.5a5 5 0 0 1 8.415 3.51A5 5 0 0 1 19.5 11.5L18 13"/><path d="m13 18-1.5 1.5a5 5 0 0 1-8.415-3.51A5 5 0 0 1 4.5 12.5L6 11"/><path d="m9 15 6-6"/>"#
);

/// Copies code.
pub(crate) static COPY: Icon = lucide!(
    "copy",
    r#"<rect width="14" height="14" x="8" y="8" rx="2" ry="2"/><path d="M4 16c-1.1 0-2-.9-2-2V4c0-1.1.9-2 2-2h10c1.1 0 2 .9 2 2"/>"#
);

/// The code was copied.
pub(crate) static CHECK: Icon = lucide!("check", r#"<path d="M20 6 9 17l-5-5"/>"#);

/// Bulleted list.
pub(crate) static BULLETS: Icon = lucide!(
    "list",
    r#"<path d="M3 5h.01"/><path d="M3 12h.01"/><path d="M3 19h.01"/><path d="M8 5h13"/><path d="M8 12h13"/><path d="M8 19h13"/>"#
);

/// Numbered list.
pub(crate) static NUMBERS: Icon = lucide!(
    "list-ordered",
    r#"<path d="M11 5h10"/><path d="M11 12h10"/><path d="M11 19h10"/><path d="M4 4h1v5"/><path d="M4 9h2"/><path d="M6.5 20H3.4c0-1 2.6-1.925 2.6-3.5a1.5 1.5 0 0 0-2.6-1.02"/>"#
);

/// Task list.
pub(crate) static TASKS: Icon = lucide!(
    "list-todo",
    r#"<path d="M13 5h8"/><path d="M13 12h8"/><path d="M13 19h8"/><path d="m3 17 2 2 4-4"/><rect x="3" y="4" width="6" height="6" rx="1"/>"#
);

/// Quote.
pub(crate) static QUOTE: Icon = lucide!(
    "text-quote",
    r#"<path d="M17 5H3"/><path d="M21 12H8"/><path d="M21 19H8"/><path d="M3 12v7"/>"#
);

/// Table.
pub(crate) static TABLE: Icon = lucide!(
    "table",
    r#"<path d="M12 3v18"/><rect width="18" height="18" x="3" y="3" rx="2"/><path d="M3 9h18"/><path d="M3 15h18"/>"#
);
