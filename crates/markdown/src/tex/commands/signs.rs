//! Single signs and brackets: where the engine takes them, and what they are beside others.

/// The commands that can be a bracket after `\left`, `\middle`, `\right` and `\big`.
const BRACKETS: &str = r"
    \{ \} \| \lbrace \rbrace \lbrack \rbrack \lparen \rparen \langle \rangle \lang \rang \lt \gt \lfloor \rfloor
    \lceil \rceil \vert \Vert \lvert \rvert \lVert \rVert \lgroup \rgroup \lmoustache \rmoustache \backslash \uparrow
    \downarrow \updownarrow \Uparrow \Downarrow \Updownarrow";

/// The signs that the engine takes for a command such as `\neq` or `\sum`. They are not for a text, and need braces to
/// be a power.
const OPERATOR_SIGNS: &str = "‼∉∌∏∐∑∷∹≔≕≘≙≚≛≝≞≟≠⋀⋁⋂⋃⟦⟧⦃⦄⦵⨀⨁⨂⨄⨆⩴";

/// The signs that the engine takes for a command such as `\int` or `\mathscr{L}`. They are not for a text.
const FORMULA_SIGNS: &str = "ℋℌℐℒℛℨℬℭℰℱℳ∫∬∭∮∯∰⌜⌝⌞⌟⟂";

/// The brackets that open, as signs and as commands. `wide_bracket` has those of East Asian keyboards.
const OPENING: &str = r"
    ( [ { ⌈ ⌊ ⌜ ⌞ ⎰ ┌ └ ⟦ ⟮ ⦃ \{ \lbrace \lBrace \lbrack \llbracket \lparen \lceil \lfloor \lgroup \llcorner
    \lmoustache \lVert \lvert \ulcorner";

/// The brackets that close.
const CLOSING: &str = r"
    ) ] } ⌉ ⌋ ⌝ ⌟ ⎱ ┐ ┘ ⟧ ⟯ ⦄ \} \rbrace \rBrace \rbrack \rrbracket \rparen \rceil \rfloor \rgroup \lrcorner
    \rmoustache \rVert \rvert \urcorner";

/// The angles that open and those that close. A line can be the other side of one, as in `|a⟩` and `⟨a|`.
const OPENING_ANGLES: &str = r"⟨ \lang \langle";
const CLOSING_ANGLES: &str = r"⟩ \rang \rangle";

/// The lines that can open and close, as in `|x|`.
const BARS: &str = r"| ‖ \| \vert \Vert";

/// The signs that stand between two sides or open something, besides the arrows and those of the blocks for mathematics.
/// The engine takes any other sign, also one that it does not know, for one like a letter. It does so with the last ones
/// here too, dashes and signs of East Asian keyboards, but they are written for `-`, `,` and the like.
const BETWEEN: &str = "(*+,-:;<=>[~±·×÷⌈⌊⌢⌣⎰┌└△▶▹◀◃◯–—―、〜";

/// The arrows and signs of mathematics that are like a letter. One that the engine does not know could be an operator.
const LIKE_LETTERS: &str = "∀∁∂∃∄∅∇√∞∠∡∢⊤⋮⋯⋱⟩⟯⧫";

/// What a bracket does.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(in crate::tex) enum Bracket {
    Opens,
    Closes,
    OpensAngle,
    ClosesAngle,
    /// A line, which can do both.
    Bar,
}

impl Bracket {
    pub(in crate::tex) fn opens(self) -> bool {
        matches!(self, Self::Opens | Self::OpensAngle)
    }

    pub(in crate::tex) fn closes(self) -> bool {
        matches!(self, Self::Closes | Self::ClosesAngle)
    }
}

/// The sign that `sign` is the wide form of, such as `+` for `＋`, or `sign` itself.
fn narrow(sign: char) -> char {
    match sign {
        '\u{ff01}'..='\u{ff5e}' => char::from_u32(sign as u32 - 0xfee0).unwrap_or(sign),
        _ => sign,
    }
}

/// What `sign` does if it is a bracket of East Asian keyboards, such as `「`. Unicode has them in pairs.
fn wide_bracket(sign: char) -> Option<Bracket> {
    let opens = match sign {
        '〈' => return Some(Bracket::OpensAngle),
        '〉' => return Some(Bracket::ClosesAngle),
        '《'..='】' | '〔'..='〛' | '｢'..='｣' => (sign as u32).is_multiple_of(2),
        '｟'..='｠' => sign == '｟',
        _ => return None,
    };
    Some(if opens {
        Bracket::Opens
    } else {
        Bracket::Closes
    })
}

/// What `name`, a sign or a command, does if it is a bracket.
pub(in crate::tex) fn bracket(name: &str) -> Option<Bracket> {
    if name.starts_with(char::is_alphanumeric) {
        // Most of a long formula.
        return None;
    }
    let sign = name.chars().next().filter(|sign| !sign.is_ascii());
    if let Some(bracket) = sign.and_then(wide_bracket) {
        return Some(bracket);
    }
    let narrow = sign.map(|sign| narrow(sign).to_string());
    let name = narrow.as_deref().unwrap_or(name);
    let kinds = [
        (OPENING, Bracket::Opens),
        (CLOSING, Bracket::Closes),
        (OPENING_ANGLES, Bracket::OpensAngle),
        (CLOSING_ANGLES, Bracket::ClosesAngle),
        (BARS, Bracket::Bar),
    ];
    let is_in = |names: &str| names.split_ascii_whitespace().any(|known| known == name);
    let mut kinds = kinds.into_iter();
    kinds.find_map(|(names, kind)| is_in(names).then_some(kind))
}

/// Whether `sign` can be in a fraction with what is beside it.
pub(in crate::tex) fn sign_is_operand(sign: char) -> bool {
    match sign {
        '\u{2190}'..='\u{22ff}' | '\u{27c0}'..='\u{27ff}' | '\u{2900}'..='\u{2bff}' => {
            LIKE_LETTERS.contains(sign)
        }
        _ => !BETWEEN.contains(narrow(sign)),
    }
}

/// Whether the command `name` is a bracket that can grow.
pub(in crate::tex) fn is_bracket(name: &str) -> bool {
    BRACKETS.split_ascii_whitespace().any(|known| known == name)
}

/// Whether `sign` can stand in a text.
pub(in crate::tex) fn sign_is_for_text(sign: char) -> bool {
    !OPERATOR_SIGNS.contains(sign) && !FORMULA_SIGNS.contains(sign)
}

/// Whether `sign` can be a power without braces.
pub(in crate::tex) fn sign_stands_alone(sign: char) -> bool {
    !OPERATOR_SIGNS.contains(sign) && !matches!(sign, '©' | '®')
}

/// Whether a `\dots` before `sign` is as high as a `\cdots`: before a sign such as `+`, an arrow and the like.
pub(in crate::tex) fn sign_makes_dots_high(sign: char) -> bool {
    matches!(
        sign,
        '*' | '+' | '-' | ':' | '<' | '=' | '>' | '±' | '×' | '÷' | '\u{2190}'..='\u{2bff}'
    )
}
