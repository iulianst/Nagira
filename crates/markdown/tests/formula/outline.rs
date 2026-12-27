//! What Read mode shows of a document, to compare it before and after an edit.

use nagira_markdown::{Block, Inline, parse_for_reading};

/// What Read mode shows of a document, block by block, without places. The formula `skipped` is only a mark, and so is
/// each `math` block with that number.
pub struct Outline {
    pub out: String,
    formulas: Vec<String>,
    skipped: usize,
}

impl Outline {
    pub fn of(text: &str, skipped: usize) -> Self {
        let mut outline = Self {
            out: String::new(),
            formulas: Vec::new(),
            skipped,
        };
        outline.blocks(&parse_for_reading(text));
        outline
    }

    fn open(&mut self, name: &str) {
        self.out.push_str(name);
        self.out.push('(');
    }

    fn formula(&mut self, tex: &str, is_display: bool) {
        let is_skipped = self.formulas.len() == self.skipped;
        let shown = if is_skipped {
            "FORMULA".to_owned()
        } else {
            format!("{tex:?}{is_display}")
        };
        self.out.push_str(&shown);
        self.formulas.push(tex.to_owned());
    }

    fn blocks(&mut self, blocks: &[Block<'_>]) {
        for block in blocks {
            match block {
                Block::Heading { level, inlines, .. } => {
                    self.open(&format!("heading{level}"));
                    self.inlines(inlines);
                }
                Block::Paragraph { inlines, .. } => {
                    self.open("paragraph");
                    self.inlines(inlines);
                }
                Block::CodeBlock {
                    info, closed, text, ..
                } => {
                    let is_math = *closed && info.as_deref().is_some_and(nagira_markdown::is_math);
                    self.open("code");
                    if is_math {
                        self.formula(text.trim_end_matches(['\r', '\n']), false);
                    } else {
                        self.out.push_str(text);
                    }
                }
                Block::Quote { blocks, .. } => {
                    self.open("quote");
                    self.blocks(blocks);
                }
                Block::List { ordered, items, .. } => {
                    self.open(&format!("list{ordered:?}"));
                    for item in items {
                        self.open(&format!("item{:?}", item.task.map(|task| task.checked)));
                        self.blocks(&item.blocks);
                        self.out.push(')');
                    }
                }
                Block::ThematicBreak { .. } => self.open("rule"),
                Block::Table { head, rows, .. } => {
                    self.open("table");
                    for cell in head.iter().chain(rows.iter().flatten()) {
                        self.open("cell");
                        self.inlines(cell);
                        self.out.push(')');
                    }
                }
            }
            self.out.push_str(")\n");
        }
    }

    fn inlines(&mut self, inlines: &[Inline<'_>]) {
        for inline in inlines {
            match inline {
                Inline::Text(text) | Inline::Html(text) => self.out.push_str(text),
                Inline::Code(code) => self.out.extend(["`", code, "`"]),
                Inline::Image { dest, alt } => self.out.extend(["!", dest, "|", alt, "|"]),
                Inline::Math {
                    tex, is_display, ..
                } => self.formula(tex, *is_display),
                Inline::Emphasis { inlines } => self.group("em", inlines),
                Inline::Strong { inlines } => self.group("strong", inlines),
                Inline::Strikethrough { inlines } => self.group("struck", inlines),
                Inline::Link { dest, inlines } => self.group(&format!("link {dest}"), inlines),
            }
        }
    }

    fn group(&mut self, name: &str, inlines: &[Inline<'_>]) {
        self.open(name);
        self.inlines(inlines);
        self.out.push(')');
    }
}
