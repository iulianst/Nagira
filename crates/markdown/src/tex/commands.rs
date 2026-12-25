//! The commands that the reader knows. The table agrees with the engine: what a command takes, and whether it is for a
//! formula, for a text or for both.
//!
//! Not in it are the ones that change what follows in a way the reader does not see, such as `\def` and `\over`, and
//! those that draw nothing where they stand, such as `\phantom`. TeX with them is not read.

use std::collections::HashMap;
use std::sync::LazyLock;

use super::{BoxName, PartKind};

/// What a command is and what it takes.
#[derive(Clone, Copy)]
pub(super) struct Command {
    pub kind: PartKind,
    /// Where it can stand.
    mode: Mode,
    /// Whether it can be a power, an index or a root without braces, with all that it takes. The engine refuses
    /// `x^\sum`. Of a few others, such as `\iff`, it would take only the first piece, and of dots such as `\cdots` it
    /// does so before some signs.
    pub stands_alone: bool,
    /// Whether the engine reads its box without braces as it reads a power. Only what `stands_alone` can be one then. A
    /// blank before it is the box, but not where something in `[` and `]` could come first.
    pub reads_as_power: bool,
    /// Whether a `*` can follow its name.
    pub has_star: bool,
    /// What it takes in `[` and `]` first, if they are there: a box or a piece.
    pub optional: Option<Argument>,
    pub arguments: &'static [Argument],
}

#[derive(Clone, Copy, PartialEq)]
enum Mode {
    Formula,
    Text,
    Both,
}

/// Something that a command takes.
#[derive(Clone, Copy)]
pub(super) enum Argument {
    /// A box with what is around the command: signs of a formula, or text.
    Box(BoxName),
    /// A box with text.
    Text(BoxName),
    /// Braces with something that is no TeX, such as a length, or that is not taken apart.
    Piece,
    /// A bracket, such as `(` or `\langle`.
    Bracket,
}

impl Command {
    /// Whether it can stand in a text, or in a formula.
    pub(super) fn is_for(&self, is_text: bool) -> bool {
        self.mode != if is_text { Mode::Formula } else { Mode::Text }
    }
}

/// Commands of the same form.
struct Row {
    names: &'static str,
    command: Command,
}

const SIGN: Command = Command {
    kind: PartKind::Sign,
    mode: Mode::Formula,
    stands_alone: true,
    reads_as_power: false,
    has_star: false,
    optional: None,
    arguments: &[],
};
const OPERATOR: Command = Command {
    stands_alone: false,
    ..SIGN
};
const SPACE: Command = Command {
    kind: PartKind::Space,
    mode: Mode::Both,
    ..SIGN
};
const LENGTH: Command = Command {
    stands_alone: false,
    arguments: PIECE,
    ..SPACE
};
const WHOLE: Command = Command {
    kind: PartKind::Whole,
    mode: Mode::Both,
    ..OPERATOR
};
const PIECE: &[Argument] = &[Argument::Piece];
const GROUP: &[Argument] = &[Argument::Box(BoxName::Group)];

/// A command with these boxes that needs braces around it in a power.
const fn built(arguments: &'static [Argument]) -> Command {
    Command {
        kind: PartKind::Built,
        arguments,
        ..OPERATOR
    }
}

static ROWS: &[Row] = &[
    Row {
        names: r"
        \alef \alefsym \aleph \Alpha \alpha \amalg \And \angle \approx \approxeq \ast \asymp \backepsilon \backprime
        \backsim \backsimeq \backslash \barwedge \Bbbk \because \Beta \beta \beth \between \bigcirc \bigstar
        \bigtriangledown \bigtriangleup \blacklozenge \blacksquare \blacktriangle \blacktriangledown \blacktriangleleft
        \blacktriangleright \bot \bowtie \Box \boxdot \boxminus \boxplus \boxtimes \bull \bullet \Bumpeq \bumpeq \Cap
        \cap \cdot \cdotp \centerdot \Chi \chi \circ \circeq \circlearrowleft \circlearrowright \circledast \circledcirc
        \circleddash \circledS \clubs \clubsuit \cnums \complement \Complex \cong \Cup \cup \curlyeqprec \curlyeqsucc
        \curlyvee \curlywedge \curvearrowleft \curvearrowright \Dagger \dagger \daleth \Darr \dArr \darr \dashleftarrow
        \dashrightarrow \dashv \ddagger \ddots \Delta \delta \diagdown \diagup \Diamond \diamond \diamonds \diamondsuit
        \digamma \div \divideontimes \Doteq \doteq \doteqdot \dotplus \doublebarwedge \doublecap \doublecup \Downarrow
        \downarrow \downdownarrows \downharpoonleft \downharpoonright \ell \empty \emptyset \Epsilon \epsilon \eqcirc
        \eqsim \eqslantgtr \eqslantless \equiv \Eta \eta \eth \exist \exists \fallingdotseq \Finv \flat \forall \frown
        \Game \Gamma \gamma \ge \geq \geqq \geqslant \gets \gg \ggg \gggtr \gimel \gnapprox \gneq \gneqq \gnsim \gt
        \gtrapprox \gtrdot \gtreqless \gtreqqless \gtrless \gtrsim \gvertneqq \Harr \hArr \harr \hbar \hearts \heartsuit
        \hookleftarrow \hookrightarrow \hslash \iiint \iint \Im \image \imageof \in \infin \infty \int \intercal \Iota
        \iota \isin \Join \Kappa \kappa \Lambda \lambda \land \lang \langle \Larr \lArr \larr \lbrace \lceil \ldotp \le
        \leadsto \Leftarrow \leftarrow \leftarrowtail \leftharpoondown \leftharpoonup \leftleftarrows \Leftrightarrow
        \leftrightarrow \leftrightarrows \leftrightharpoons \leftrightsquigarrow \leftthreetimes \leq \leqq \leqslant
        \lessapprox \lessdot \lesseqgtr \lesseqqgtr \lessgtr \lesssim \lfloor \lgroup \lhd \ll \llcorner \Lleftarrow
        \lll \llless \lmoustache \lnapprox \lneq \lneqq \lnot \lnsim \Longleftarrow \longleftarrow \Longleftrightarrow
        \longleftrightarrow \longmapsto \Longrightarrow \longrightarrow \looparrowleft \looparrowright \lor \lozenge
        \lparen \Lrarr \lrArr \lrarr \lrcorner \Lsh \lt \ltimes \lVert \lvert \lvertneqq \mapsto \mathellipsis
        \mathsterling \measuredangle \mho \mid \models \mp \Mu \mu \multimap \N \nabla \natnums \natural \ncong \nearrow
        \neg \nexists \ngeq \ngeqq \ngeqslant \ngtr \ni \nLeftarrow \nleftarrow \nLeftrightarrow \nleftrightarrow \nleq
        \nleqq \nleqslant \nless \nmid \nparallel \nprec \npreceq \nRightarrow \nrightarrow \nshortmid \nshortparallel
        \nsim \nsubseteq \nsubseteqq \nsucc \nsucceq \nsupseteq \nsupseteqq \ntriangleleft \ntrianglelefteq
        \ntriangleright \ntrianglerighteq \Nu \nu \nVDash \nVdash \nvDash \nvdash \nwarrow \odot \oiiint \oiint \oint
        \Omega \omega \Omicron \omicron \ominus \oplus \origof \oslash \otimes \owns \parallel \partial \perp \Phi \phi
        \Pi \pi \pitchfork \plusmn \pm \prec \precapprox \preccurlyeq \preceq \precnapprox \precneqq \precnsim \precsim
        \prime \propto \Psi \psi \R \rang \rangle \Rarr \rArr \rarr \rbrace \rceil \Re \real \Reals \reals \restriction
        \rfloor \rgroup \rhd \Rho \rho \Rightarrow \rightarrow \rightarrowtail \rightharpoondown \rightharpoonup
        \rightleftarrows \rightleftharpoons \rightrightarrows \rightsquigarrow \rightthreetimes \risingdotseq
        \rmoustache \rparen \Rrightarrow \Rsh \rtimes \rVert \rvert \sdot \searrow \setminus \sharp \shortmid
        \shortparallel \Sigma \sigma \sim \simeq \smallfrown \smallsetminus \smallsmile \smile \spades \spadesuit
        \sphericalangle \sqcap \sqcup \sqsubset \sqsubseteq \sqsupset \sqsupseteq \square \star \sub \sube \Subset
        \subset \subseteq \subseteqq \subsetneq \subsetneqq \succ \succapprox \succcurlyeq \succeq \succnapprox
        \succneqq \succnsim \succsim \supe \Supset \supset \supseteq \supseteqq \supsetneq \supsetneqq \surd \swarrow
        \Tau \tau \therefore \Theta \theta \thetasym \thickapprox \thicksim \times \to \top \triangle \triangledown
        \triangleleft \trianglelefteq \triangleq \triangleright \trianglerighteq \twoheadleftarrow \twoheadrightarrow
        \Uarr \uArr \uarr \ulcorner \unlhd \unrhd \Uparrow \uparrow \Updownarrow \updownarrow \upharpoonleft
        \upharpoonright \uplus \Upsilon \upsilon \upuparrows \urcorner \varDelta \varepsilon \varGamma \varkappa
        \varLambda \varnothing \varOmega \varPhi \varphi \varPi \varpi \varpropto \varPsi \varrho \varSigma \varsigma
        \varsubsetneq \varsubsetneqq \varsupsetneq \varsupsetneqq \varTheta \vartheta \vartriangle \vartriangleleft
        \vartriangleright \varUpsilon \varXi \Vdash \vDash \vdash \vee \veebar \Vert \vert \Vvdash \wedge \weierp \wp
        \wr \Xi \xi \Z \Zeta \zeta \|",
        command: SIGN,
    },
    Row {
        names: r"
        \approxcolon \approxcoloncolon \arccos \arcctg \arcsin \arctan \arctg \arg \argmax \argmin \bigcap \bigcup
        \bigodot \bigoplus \bigotimes \bigsqcup \biguplus \bigvee \bigwedge \bmod \cdots \ch \colon \Colonapprox
        \colonapprox \coloncolon \coloncolonapprox \coloncolonequals \coloncolonminus \coloncolonsim \Coloneq \coloneq
        \Coloneqq \coloneqq \colonequals \colonminus \Colonsim \colonsim \coprod \cos \cosec \cosh \cot \cotg \coth \csc
        \ctg \cth \dblcolon \deg \det \dim \dotsb \dotsi \dotsm \Eqcolon \eqcolon \Eqqcolon \eqqcolon \equalscolon
        \equalscoloncolon \exp \gcd \hom \iff \imath \impliedby \implies \inf \injlim \intop \jmath \ker \lBrace \lg
        \lim \liminf \limsup \llbracket \ln \log \max \min \minuscolon \minuscoloncolon \minuso \ne \neq \not \notin
        \notni \plim \Pr \prod \projlim \ratio \rBrace \rrbracket \sec \sh \simcolon \simcoloncolon \sin \sinh \smallint
        \sum \sup \tan \tanh \tg \th \varinjlim \varliminf \varlimsup \varprojlim \vcentcolon",
        command: OPERATOR,
    },
    Row {
        names: r"
        \# \$ \% \& \_ \checkmark \circledR \dag \ddag \degree \KaTeX \LaTeX \lbrack \ldots \maltese \P \pounds \rbrack
        \S \sect \TeX \vdots \yen \{ \}",
        command: Command {
            mode: Mode::Both,
            ..SIGN
        },
    },
    Row {
        names: r"\AA \aa \copyright \dots \dotsc \dotso \dotsx \textcopyright \textregistered",
        command: Command {
            mode: Mode::Both,
            ..OPERATOR
        },
    },
    Row {
        names: r"
        \AE \ae \i \j \O \o \OE \oe \ss \textasciicircum \textasciitilde \textbackslash \textbar \textbardbl
        \textbraceleft \textbraceright \textdagger \textdaggerdbl \textdegree \textdollar \textellipsis \textemdash
        \textendash \textgreater \textless \textquotedblleft \textquotedblright \textquoteleft \textquoteright
        \textsterling \textunderscore",
        command: Command {
            mode: Mode::Text,
            ..SIGN
        },
    },
    Row {
        names: r"
        \Big \big \Bigg \bigg \Biggl \biggl \Biggm \biggm \Biggr \biggr \Bigl \bigl \Bigm \bigm \Bigr \bigr",
        command: Command {
            arguments: &[Argument::Bracket],
            ..OPERATOR
        },
    },
    Row {
        names: r"
        \, \: \; \> \! \thinspace \medspace \thickspace \negthinspace \negmedspace \negthickspace \nobreakspace
        \space",
        command: SPACE,
    },
    Row {
        names: r"\enskip \enspace \hfill \qquad \quad",
        command: Command {
            stands_alone: false,
            ..SPACE
        },
    },
    Row {
        names: r"\allowbreak \nobreak \nonumber \notag",
        command: Command {
            mode: Mode::Formula,
            stands_alone: false,
            ..SPACE
        },
    },
    Row {
        names: r"\hskip \kern \mkern \mskip",
        command: LENGTH,
    },
    Row {
        names: r"\hspace",
        command: Command {
            has_star: true,
            ..LENGTH
        },
    },
    Row {
        names: r"
        \displaystyle \textstyle \scriptstyle \scriptscriptstyle
        \bf \cal \footnotesize \Huge \huge \it \LARGE \Large \large \normalsize \rm \scriptsize \sf \sixptsize \small
        \tiny \tt",
        command: Command {
            kind: PartKind::Switch,
            mode: Mode::Both,
            ..OPERATOR
        },
    },
    Row {
        names: r"\frac \dfrac \tfrac \cfrac",
        command: Command {
            stands_alone: true,
            ..built(&[
                Argument::Box(BoxName::Numerator),
                Argument::Box(BoxName::Denominator),
            ])
        },
    },
    Row {
        names: r"\binom \dbinom \tbinom",
        command: Command {
            stands_alone: true,
            ..built(&[Argument::Box(BoxName::Above), Argument::Box(BoxName::Below)])
        },
    },
    Row {
        names: r"\genfrac",
        command: Command {
            stands_alone: true,
            ..built(&[
                Argument::Piece,
                Argument::Piece,
                Argument::Piece,
                Argument::Piece,
                Argument::Box(BoxName::Numerator),
                Argument::Box(BoxName::Denominator),
            ])
        },
    },
    Row {
        names: r"\sqrt",
        command: Command {
            reads_as_power: true,
            optional: Some(Argument::Box(BoxName::RootIndex)),
            ..built(&[Argument::Box(BoxName::Root)])
        },
    },
    Row {
        names: r"\overset \stackrel",
        command: built(&[Argument::Box(BoxName::Above), Argument::Box(BoxName::Group)]),
    },
    Row {
        names: r"\underset",
        command: built(&[Argument::Box(BoxName::Below), Argument::Box(BoxName::Group)]),
    },
    Row {
        names: r"
        \xhookleftarrow \xhookrightarrow \xLeftarrow \xleftarrow \xleftequilibrium \xleftharpoondown \xleftharpoonup
        \xLeftrightarrow \xleftrightarrow \xleftrightharpoons \xlongequal \xmapsto \xRightarrow \xrightarrow
        \xrightequilibrium \xrightharpoondown \xrightharpoonup \xrightleftarrows \xrightleftharpoons \xtofrom
        \xtwoheadleftarrow \xtwoheadrightarrow",
        command: Command {
            optional: Some(Argument::Box(BoxName::Below)),
            ..built(&[Argument::Box(BoxName::Above)])
        },
    },
    Row {
        names: r"
        \acute \bar \breve \check \dot \ddot \dddot \ddddot \grave \hat \mathring \tilde \vec \widecheck \widehat
        \widetilde \overgroup \overleftarrow \overleftharpoon \overleftrightarrow \overline \overlinesegment
        \overrightarrow \Overrightarrow \overrightharpoon \undergroup \underleftarrow \underleftrightarrow
        \underlinesegment \underrightarrow \utilde \overbrace \overbracket \underbrace \underbracket \bcancel \boxed
        \cancel \centernot \phase \slashed \xcancel \mod \pmod \pod \vcenter",
        command: built(GROUP),
    },
    Row {
        names: r"\mathbin \mathclose \mathinner \mathop \mathopen \mathord \mathpunct \mathrel",
        command: Command {
            reads_as_power: true,
            ..built(GROUP)
        },
    },
    Row {
        names: r"\mathclap \mathllap \mathrlap \sout \underline",
        command: Command {
            mode: Mode::Both,
            ..built(GROUP)
        },
    },
    Row {
        names: r"\smash",
        command: Command {
            mode: Mode::Both,
            stands_alone: true,
            optional: Some(Argument::Piece),
            ..built(GROUP)
        },
    },
    Row {
        names: r"\bra \Bra \ket \Ket \braket",
        command: built(&[Argument::Box(BoxName::Brackets)]),
    },
    Row {
        names: r"
        \mathbb \mathbf \mathcal \mathfrak \mathit \mathnormal \mathrm \mathscr \mathsf \mathsfit \mathtt \Bbb \bold
        \frak",
        command: Command {
            stands_alone: true,
            ..built(&[Argument::Box(BoxName::Letters)])
        },
    },
    Row {
        names: r"\bm \boldsymbol",
        command: built(&[Argument::Box(BoxName::Letters)]),
    },
    Row {
        names: r"\operatorname",
        command: Command {
            has_star: true,
            ..built(&[Argument::Box(BoxName::Letters)])
        },
    },
    Row {
        names: r"\pmb",
        command: Command {
            mode: Mode::Both,
            ..built(&[Argument::Box(BoxName::Letters)])
        },
    },
    Row {
        names: r#"\' \` \^ \~ \= \. \" \c \H \r \u \v \textcircled"#,
        command: Command {
            mode: Mode::Both,
            reads_as_power: true,
            ..built(&[Argument::Box(BoxName::Letters)])
        },
    },
    Row {
        names: r"
        \text \textbf \textit \textmd \textnormal \textrm \textsc \textsf \textsl \texttt \textup",
        command: Command {
            mode: Mode::Both,
            stands_alone: true,
            ..built(&[Argument::Text(BoxName::Text)])
        },
    },
    Row {
        names: r"\clap \emph \fbox \hbox \llap \rlap \underbar",
        command: Command {
            mode: Mode::Both,
            ..built(&[Argument::Text(BoxName::Text)])
        },
    },
    Row {
        names: r"\angl",
        command: built(&[Argument::Text(BoxName::Text)]),
    },
    Row {
        names: r"\raisebox",
        command: Command {
            mode: Mode::Both,
            ..built(&[Argument::Piece, Argument::Text(BoxName::Text)])
        },
    },
    Row {
        names: r"\ce \pu",
        command: Command {
            mode: Mode::Formula,
            arguments: PIECE,
            ..WHOLE
        },
    },
    Row {
        names: r"\substack",
        command: Command {
            mode: Mode::Formula,
            stands_alone: true,
            arguments: PIECE,
            ..WHOLE
        },
    },
    Row {
        names: r"\color",
        command: Command {
            optional: Some(Argument::Piece),
            arguments: PIECE,
            ..WHOLE
        },
    },
    Row {
        names: r"\textcolor \rule",
        command: Command {
            optional: Some(Argument::Piece),
            arguments: &[Argument::Piece; 2],
            ..WHOLE
        },
    },
    Row {
        names: r"\colorbox",
        command: Command {
            arguments: &[Argument::Piece; 2],
            ..WHOLE
        },
    },
    Row {
        names: r"\fcolorbox",
        command: Command {
            arguments: &[Argument::Piece; 3],
            ..WHOLE
        },
    },
];

/// What is not a part by itself, and `\bond` of a reaction. A piece can have them, besides the commands of the table.
const IN_PIECES: &[&str] = &[
    r"\ ",
    r"\\",
    r"\cr",
    r"\left",
    r"\middle",
    r"\right",
    r"\limits",
    r"\nolimits",
    r"\begin",
    r"\end",
    r"\bond",
];

/// The commands that can be a bracket after `\left`, `\middle`, `\right` and `\big`.
const BRACKETS: &str = r"
    \{ \} \| \lbrace \rbrace \lbrack \rbrack \lparen \rparen \langle \rangle \lang \rang \lt \gt \lfloor \rfloor
    \lceil \rceil \vert \Vert \lvert \rvert \lVert \rVert \lgroup \rgroup \lmoustache \rmoustache \backslash \uparrow
    \downarrow \updownarrow \Uparrow \Downarrow \Updownarrow";

/// The environments that the engine has. Those for proofs have commands of their own, which the reader does not know.
const ENVIRONMENTS: &str = "
    matrix pmatrix bmatrix Bmatrix vmatrix Vmatrix matrix* pmatrix* bmatrix* Bmatrix* vmatrix* Vmatrix* smallmatrix
    array darray subarray cases dcases rcases drcases align align* aligned split alignat alignat* alignedat gather
    gather* gathered equation equation* CD";

/// The signs that the engine takes for a command such as `\neq` or `\sum`. They are not for a text, and need braces to
/// be a power.
const OPERATOR_SIGNS: &str = "‼∉∌∏∐∑∷∹≔≕≘≙≚≛≝≞≟≠⋀⋁⋂⋃⟦⟧⦃⦄⦵⨀⨁⨂⨄⨆⩴";

/// The signs that the engine takes for a command such as `\int` or `\mathscr{L}`. They are not for a text.
const FORMULA_SIGNS: &str = "ℋℌℐℒℛℨℬℭℰℱℳ∫∬∭∮∯∰⌜⌝⌞⌟⟂";

/// The table by name. A formula of some KiB has thousands of commands, and is read with each key.
static BY_NAME: LazyLock<HashMap<&str, &Command>> = LazyLock::new(|| {
    let of_row = |row: &'static Row| names(row).map(move |name| (name, &row.command));
    ROWS.iter().flat_map(of_row).collect()
});

fn names(row: &Row) -> impl Iterator<Item = &'static str> + use<> {
    row.names.split_ascii_whitespace()
}

/// The commands that the reader knows, each with its backslash and the number of boxes that it must have, for the test
/// against the engine. A length, a color and the bracket of `\big` count as a box here, one in `[` and `]` does not.
pub fn commands() -> impl Iterator<Item = (&'static str, usize)> {
    ROWS.iter()
        .flat_map(|row| names(row).map(move |name| (name, row.command.arguments.len())))
}

/// What the reader knows of the command `name`, which has its backslash.
pub(super) fn find(name: &str) -> Option<&'static Command> {
    BY_NAME.get(name).copied()
}

/// Whether a piece that is not taken apart can have the command `name`.
pub(super) fn can_be_in_a_piece(name: &str) -> bool {
    find(name).is_some() || IN_PIECES.contains(&name)
}

/// Whether the command `name` is a bracket that can grow.
pub(super) fn is_bracket(name: &str) -> bool {
    BRACKETS.split_ascii_whitespace().any(|known| known == name)
}

/// Whether the reader knows the environment `name`.
pub(super) fn is_environment(name: &str) -> bool {
    ENVIRONMENTS
        .split_ascii_whitespace()
        .any(|known| known == name)
}

/// Whether `sign` can stand in a text.
pub(super) fn sign_is_for_text(sign: char) -> bool {
    !OPERATOR_SIGNS.contains(sign) && !FORMULA_SIGNS.contains(sign)
}

/// Whether `sign` can be a power without braces.
pub(super) fn sign_stands_alone(sign: char) -> bool {
    !OPERATOR_SIGNS.contains(sign) && !matches!(sign, '©' | '®')
}

/// Whether a `\dots` before `sign` is as high as a `\cdots`: before a sign such as `+`, an arrow and the like.
pub(super) fn sign_makes_dots_high(sign: char) -> bool {
    matches!(
        sign,
        '*' | '+' | '-' | ':' | '<' | '=' | '>' | '±' | '×' | '÷' | '\u{2190}'..='\u{2bff}'
    )
}
