//! The commands that the reader knows. The table agrees with the engine: what a command takes, and whether it is for a
//! formula, for a text or for both.
//!
//! Not in it are the ones that change what follows in a way the reader does not see, such as `\def` and `\over`, and
//! those that draw nothing where they stand, such as `\phantom`. TeX with them is not read.

mod signs;

use std::collections::HashMap;
use std::sync::LazyLock;

pub(super) use self::signs::{
    Bracket, bracket, is_bracket, sign_is_for_text, sign_is_operand, sign_makes_dots_high,
    sign_stands_alone,
};
use super::{BoxName, PartKind};

/// What a command is and what it takes.
#[expect(clippy::struct_excessive_bools, reason = "each is a fact of its own")]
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
    /// Whether it can be in a fraction with what is beside it: a letter, a function or a root, and not `+`, `=` or a sum.
    pub is_operand: bool,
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
    is_operand: false,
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
    is_operand: true,
    ..SIGN
};
const LENGTH: Command = Command {
    stands_alone: false,
    is_operand: false,
    arguments: PIECE,
    ..SPACE
};
const WHOLE: Command = Command {
    kind: PartKind::Whole,
    mode: Mode::Both,
    is_operand: true,
    ..OPERATOR
};
const PIECE: &[Argument] = &[Argument::Piece];
const GROUP: &[Argument] = &[Argument::Box(BoxName::Group)];

/// A command with these boxes that needs braces around it in a power.
const fn built(arguments: &'static [Argument]) -> Command {
    Command {
        kind: PartKind::Built,
        is_operand: true,
        arguments,
        ..OPERATOR
    }
}

static ROWS: &[Row] = &[
    Row {
        names: r"
        \alef \alefsym \aleph \Alpha \alpha \angle \backprime \backslash \Bbbk \Beta \beta \beth \bigstar \blacklozenge
        \blacksquare \blacktriangle \blacktriangledown \bot \Box \Chi \chi \circledS \clubs \clubsuit \cnums \complement
        \Complex \daleth \ddots \Delta \delta \diagdown \diagup \Diamond \diamonds \diamondsuit \digamma \ell \empty
        \emptyset \Epsilon \epsilon \Eta \eta \eth \exist \exists \Finv \flat \forall \Game \Gamma \gamma \gimel \hbar
        \hearts \heartsuit \hslash \Im \image \infin \infty \Iota \iota \Kappa \kappa \Lambda \lambda \lnot \lozenge
        \mathellipsis \mathsterling \measuredangle \mho \Mu \mu \N \nabla \natnums \natural \neg \nexists \Nu \nu \Omega
        \omega \Omicron \omicron \partial \Phi \phi \Pi \pi \prime \Psi \psi \R \Re \real \Reals \reals \Rho \rho \sharp
        \Sigma \sigma \spades \spadesuit \sphericalangle \square \surd \Tau \tau \Theta \theta \thetasym \top \triangle
        \triangledown \Upsilon \upsilon \varDelta \varepsilon \varGamma \varkappa \varLambda \varnothing \varOmega
        \varPhi \varphi \varPi \varpi \varPsi \varrho \varSigma \varsigma \varTheta \vartheta \varUpsilon \varXi \Vert
        \vert \weierp \wp \Xi \xi \Z \Zeta \zeta \|",
        command: Command {
            is_operand: true,
            ..SIGN
        },
    },
    Row {
        names: r"
        \amalg \And \approx \approxeq \ast \asymp \backepsilon \backsim \backsimeq \barwedge \because \between \bigcirc
        \bigtriangledown \bigtriangleup \blacktriangleleft \blacktriangleright \bowtie \boxdot \boxminus \boxplus
        \boxtimes \bull \bullet \Bumpeq \bumpeq \Cap \cap \cdot \cdotp \centerdot \circ \circeq \circlearrowleft
        \circlearrowright \circledast \circledcirc \circleddash \cong \Cup \cup \curlyeqprec \curlyeqsucc \curlyvee
        \curlywedge \curvearrowleft \curvearrowright \Dagger \dagger \Darr \dArr \darr \dashleftarrow \dashrightarrow
        \dashv \ddagger \diamond \div \divideontimes \Doteq \doteq \doteqdot \dotplus \doublebarwedge \doublecap
        \doublecup \Downarrow \downarrow \downdownarrows \downharpoonleft \downharpoonright \eqcirc \eqsim \eqslantgtr
        \eqslantless \equiv \fallingdotseq \frown \ge \geq \geqq \geqslant \gets \gg \ggg \gggtr \gnapprox \gneq \gneqq
        \gnsim \gt \gtrapprox \gtrdot \gtreqless \gtreqqless \gtrless \gtrsim \gvertneqq \Harr \hArr \harr
        \hookleftarrow \hookrightarrow \iiint \iint \imageof \in \int \intercal \isin \Join \land \lang \langle \Larr
        \lArr \larr \lbrace \lceil \ldotp \le \leadsto \Leftarrow \leftarrow \leftarrowtail \leftharpoondown
        \leftharpoonup \leftleftarrows \Leftrightarrow \leftrightarrow \leftrightarrows \leftrightharpoons
        \leftrightsquigarrow \leftthreetimes \leq \leqq \leqslant \lessapprox \lessdot \lesseqgtr \lesseqqgtr \lessgtr
        \lesssim \lfloor \lgroup \lhd \ll \llcorner \Lleftarrow \lll \llless \lmoustache \lnapprox \lneq \lneqq \lnsim
        \Longleftarrow \longleftarrow \Longleftrightarrow \longleftrightarrow \longmapsto \Longrightarrow
        \longrightarrow \looparrowleft \looparrowright \lor \lparen \Lrarr \lrArr \lrarr \lrcorner \Lsh \lt \ltimes
        \lVert \lvert \lvertneqq \mapsto \mid \models \mp \multimap \ncong \nearrow \ngeq \ngeqq \ngeqslant \ngtr \ni
        \nLeftarrow \nleftarrow \nLeftrightarrow \nleftrightarrow \nleq \nleqq \nleqslant \nless \nmid \nparallel \nprec
        \npreceq \nRightarrow \nrightarrow \nshortmid \nshortparallel \nsim \nsubseteq \nsubseteqq \nsucc \nsucceq
        \nsupseteq \nsupseteqq \ntriangleleft \ntrianglelefteq \ntriangleright \ntrianglerighteq \nVDash \nVdash \nvDash
        \nvdash \nwarrow \odot \oiiint \oiint \oint \ominus \oplus \origof \oslash \otimes \owns \parallel \perp
        \pitchfork \plusmn \pm \prec \precapprox \preccurlyeq \preceq \precnapprox \precneqq \precnsim \precsim \propto
        \rang \rangle \Rarr \rArr \rarr \rbrace \rceil \restriction \rfloor \rgroup \rhd \Rightarrow \rightarrow
        \rightarrowtail \rightharpoondown \rightharpoonup \rightleftarrows \rightleftharpoons \rightrightarrows
        \rightsquigarrow \rightthreetimes \risingdotseq \rmoustache \rparen \Rrightarrow \Rsh \rtimes \rVert \rvert
        \sdot \searrow \setminus \shortmid \shortparallel \sim \simeq \smallfrown \smallsetminus \smallsmile \smile
        \sqcap \sqcup \sqsubset \sqsubseteq \sqsupset \sqsupseteq \star \sub \sube \Subset \subset \subseteq \subseteqq
        \subsetneq \subsetneqq \succ \succapprox \succcurlyeq \succeq \succnapprox \succneqq \succnsim \succsim \supe
        \Supset \supset \supseteq \supseteqq \supsetneq \supsetneqq \swarrow \therefore \thickapprox \thicksim \times
        \to \triangleleft \trianglelefteq \triangleq \triangleright \trianglerighteq \twoheadleftarrow
        \twoheadrightarrow \Uarr \uArr \uarr \ulcorner \unlhd \unrhd \Uparrow \uparrow \Updownarrow \updownarrow
        \upharpoonleft \upharpoonright \uplus \upuparrows \urcorner \varpropto \varsubsetneq \varsubsetneqq
        \varsupsetneq \varsupsetneqq \vartriangle \vartriangleleft \vartriangleright \Vdash \vDash \vdash \vee \veebar
        \Vvdash \wedge \wr",
        command: SIGN,
    },
    Row {
        names: r"
        \arccos \arcctg \arcsin \arctan \arctg \arg \cdots \ch \cos \cosec \cosh \cot \cotg \coth \csc \ctg \cth \deg
        \dim \dotsb \dotsi \dotsm \exp \hom \imath \jmath \ker \lg \ln \log \sec \sh \sin \sinh \tan \tanh \tg \th",
        command: Command {
            is_operand: true,
            ..OPERATOR
        },
    },
    Row {
        names: r"
        \approxcolon \approxcoloncolon \argmax \argmin \bigcap \bigcup \bigodot \bigoplus \bigotimes \bigsqcup \biguplus
        \bigvee \bigwedge \bmod \colon \Colonapprox \colonapprox \coloncolon \coloncolonapprox \coloncolonequals
        \coloncolonminus \coloncolonsim \Coloneq \coloneq \Coloneqq \coloneqq \colonequals \colonminus \Colonsim
        \colonsim \coprod \dblcolon \det \Eqcolon \eqcolon \Eqqcolon \eqqcolon \equalscolon \equalscoloncolon \gcd \iff
        \impliedby \implies \inf \injlim \intop \lBrace \lim \liminf \limsup \llbracket \max \min \minuscolon
        \minuscoloncolon \minuso \ne \neq \not \notin \notni \plim \Pr \prod \projlim \ratio \rBrace \rrbracket
        \simcolon \simcoloncolon \smallint \sum \sup \varinjlim \varliminf \varlimsup \varprojlim \vcentcolon",
        command: OPERATOR,
    },
    Row {
        names: r"
        \# \$ \% \& \_ \checkmark \circledR \dag \ddag \degree \KaTeX \LaTeX \lbrack \ldots \maltese \P \pounds \rbrack
        \S \sect \TeX \vdots \yen \{ \}",
        command: Command {
            mode: Mode::Both,
            is_operand: true,
            ..SIGN
        },
    },
    Row {
        names: r"\AA \aa \copyright \dots \dotsc \dotso \dotsx \textcopyright \textregistered",
        command: Command {
            mode: Mode::Both,
            is_operand: true,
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
            is_operand: false,
            ..SPACE
        },
    },
    Row {
        names: r"\allowbreak \nobreak \nonumber \notag",
        command: Command {
            mode: Mode::Formula,
            stands_alone: false,
            is_operand: false,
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
        names: r"\overset",
        command: built(&[Argument::Box(BoxName::Above), Argument::Box(BoxName::Group)]),
    },
    Row {
        names: r"\stackrel",
        command: Command {
            is_operand: false,
            ..built(&[Argument::Box(BoxName::Above), Argument::Box(BoxName::Group)])
        },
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
            is_operand: false,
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
        \cancel \phase \slashed \xcancel \vcenter",
        command: built(GROUP),
    },
    Row {
        names: r"\centernot \mod \pmod \pod",
        command: Command {
            is_operand: false,
            ..built(GROUP)
        },
    },
    Row {
        names: r"\mathclose \mathinner \mathord",
        command: Command {
            reads_as_power: true,
            ..built(GROUP)
        },
    },
    Row {
        names: r"\mathbin \mathop \mathopen \mathpunct \mathrel",
        command: Command {
            reads_as_power: true,
            is_operand: false,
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
            is_operand: false,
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

/// The environments that the engine has. Those for proofs have commands of their own, which the reader does not know.
const ENVIRONMENTS: &str = "
    matrix pmatrix bmatrix Bmatrix vmatrix Vmatrix matrix* pmatrix* bmatrix* Bmatrix* vmatrix* Vmatrix* smallmatrix
    array darray subarray cases dcases rcases drcases align align* aligned split alignat alignat* alignedat gather
    gather* gathered equation equation* CD";

/// Those of them whose cells the caret can be in.
const GRIDS: &str = "
    matrix pmatrix bmatrix Bmatrix vmatrix Vmatrix smallmatrix array cases aligned";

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

/// Whether the reader knows the environment `name`.
pub(super) fn is_environment(name: &str) -> bool {
    names_have(ENVIRONMENTS, name)
}

/// Whether each cell of the environment `name` is a box.
pub(super) fn is_grid(name: &str) -> bool {
    names_have(GRIDS, name)
}

fn names_have(names: &str, name: &str) -> bool {
    names.split_ascii_whitespace().any(|known| known == name)
}
