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

/// The signs that are like a letter, besides letters, digits and those of `is_thing`. `narrow` finds the wide ones here.
/// `\u{2206}` is the Δ that a key of a mac types.
const LIKE_LETTERS: &str = "\
    !\"#$%&'./?@`\u{a0}¢£¤¥§¨©¬®°´¶˘˙˚٪٫٬\u{2009}\u{200a}\u{202f}‘’“”†‡‥…‼⁄\
    ∀∁∂∃∄∅\u{2206}∇√∞∠∡∢⊤⋮⋯⋱⌀╱╲■□▲▼▽◊○★✓✠⧫￠￡￢￥￦";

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

/// Whether `sign` is of a block that has no operators: marks on letters and what joins them, money, units, pictures, and
/// letters for mathematics, with a `𝜕` and a `𝛁`.
fn is_thing(sign: char) -> bool {
    matches!(
        sign,
        '\u{900}'..='\u{1fff}'
            | '\u{200c}'..='\u{200d}'
            | '\u{2030}'..='\u{2037}'
            | '\u{20a0}'..='\u{214f}'
            | '\u{2600}'..='\u{26ff}'
            | '\u{3099}'..='\u{309a}'
            | '\u{3200}'..='\u{33ff}'
            | '\u{a800}'..='\u{abff}'
            | '\u{fe00}'..='\u{fe0f}'
            | '\u{1d400}'..='\u{1d7ff}'
            | '\u{1f300}'..='\u{1f6ff}'
            | '\u{1f900}'..='\u{1faff}'
    )
}

/// Whether `sign` is surely like a letter, so that it can be in a fraction with what is beside it. All else could be
/// written for a `+`, a `,` or an arrow, also where the engine takes it for a letter, as it does with a sign that it does
/// not know.
pub(in crate::tex) fn sign_is_operand(sign: char) -> bool {
    sign.is_alphanumeric() || is_thing(sign) || LIKE_LETTERS.contains(narrow(sign))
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
