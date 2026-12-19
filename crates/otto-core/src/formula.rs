//! Row-wise formulas over a table's columns: `log10(IL2)`, `(Treated - Control) / Control
//! * 100`, `IL2 / IFNg`.
//!
//! One value per row, computed from that row's own cells. There are no functions over a
//! whole column (a mean, a total), because a column that quietly depends on every other
//! row cannot be recomputed from the cells that changed, and that is what keeps editing a
//! big table cheap.
//!
//! A row with any input missing comes out missing rather than zero: a blank cell is "not
//! measured", and treating it as zero would quietly invent a measurement. The same goes
//! for anything arithmetic cannot answer -- dividing by zero, the log of a negative
//! number -- which is left blank instead of becoming an infinity that then draws.

use std::fmt::Write as _;

use crate::spec::COMBINE_SEP;
use crate::table::DataTable;
use crate::CoreError;

/// A parsed formula. Keeps the text it came from so it can be shown and re-parsed.
#[derive(Clone, Debug, PartialEq)]
pub struct Formula {
    text: String,
    root: Node,
    /// Columns the formula reads, in the order they first appear.
    columns: Vec<String>,
}

#[derive(Clone, Debug, PartialEq)]
enum Node {
    Number(f64),
    /// Index into [`Formula::columns`].
    Column(usize),
    Neg(Box<Node>),
    Binary { op: Op, lhs: Box<Node>, rhs: Box<Node> },
    Call { f: Func, args: Vec<Node> },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Op {
    Add,
    Sub,
    Mul,
    Div,
    Pow,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Func {
    Log10,
    Log2,
    Ln,
    Log,
    Exp,
    Sqrt,
    Abs,
    Round,
    Floor,
    Ceil,
    Min,
    Max,
}

impl Func {
    fn named(name: &str) -> Option<Func> {
        Some(match name {
            "log10" => Func::Log10,
            "log2" => Func::Log2,
            "ln" => Func::Ln,
            "log" => Func::Log,
            "exp" => Func::Exp,
            "sqrt" => Func::Sqrt,
            "abs" => Func::Abs,
            "round" => Func::Round,
            "floor" => Func::Floor,
            "ceil" => Func::Ceil,
            "min" => Func::Min,
            "max" => Func::Max,
            _ => return None,
        })
    }

    /// How many arguments the function takes: `log` takes the value and the base.
    fn arity(self) -> (usize, usize) {
        match self {
            Func::Log => (2, 2),
            Func::Min | Func::Max => (2, usize::MAX),
            _ => (1, 1),
        }
    }

    fn name(self) -> &'static str {
        match self {
            Func::Log10 => "log10",
            Func::Log2 => "log2",
            Func::Ln => "ln",
            Func::Log => "log",
            Func::Exp => "exp",
            Func::Sqrt => "sqrt",
            Func::Abs => "abs",
            Func::Round => "round",
            Func::Floor => "floor",
            Func::Ceil => "ceil",
            Func::Min => "min",
            Func::Max => "max",
        }
    }
}

/// Every function the formula bar understands, each with a line saying what it does. The
/// formula field shows one chip per entry, and a typo is answered with the signatures.
pub const FUNCTION_HELP: &[(&str, &str)] = &[
    ("log10(x)", "Logarithm base 10 — the one a log axis counts in."),
    ("log2(x)", "Logarithm base 2, for fold changes."),
    ("ln(x)", "Natural logarithm, base e."),
    ("log(x, base)", "Logarithm in any base."),
    ("exp(x)", "e to the power of x, which undoes ln."),
    ("sqrt(x)", "Square root."),
    ("abs(x)", "Distance from zero, sign dropped."),
    ("round(x)", "To the nearest whole number."),
    ("floor(x)", "Down to a whole number."),
    ("ceil(x)", "Up to a whole number."),
    ("min(a, b, …)", "The smallest of its arguments."),
    ("max(a, b, …)", "The largest of its arguments."),
];

/// The signatures alone, for an error message.
pub fn function_signatures() -> String {
    FUNCTION_HELP.iter().map(|(sig, _)| *sig).collect::<Vec<_>>().join(", ")
}

#[derive(Clone, Debug, PartialEq)]
enum Token {
    Num(f64),
    Name(String),
    Op(char),
    Open,
    Close,
    Comma,
}

fn lex(src: &str) -> Result<Vec<Token>, CoreError> {
    let mut out = Vec::new();
    let cs: Vec<char> = src.chars().collect();
    let mut i = 0;
    while i < cs.len() {
        let c = cs[i];
        match c {
            c if c.is_whitespace() => i += 1,
            '(' => {
                out.push(Token::Open);
                i += 1;
            }
            ')' => {
                out.push(Token::Close);
                i += 1;
            }
            ',' => {
                out.push(Token::Comma);
                i += 1;
            }
            '+' | '-' | '*' | '/' | '^' => {
                out.push(Token::Op(c));
                i += 1;
            }
            // A column whose name has spaces or punctuation in it: [Tumor weight].
            '[' => {
                let start = i + 1;
                let end = cs[start..].iter().position(|&c| c == ']').map(|p| start + p).ok_or_else(|| {
                    CoreError::Invalid("a column name opened with [ is never closed with ]".into())
                })?;
                out.push(Token::Name(cs[start..end].iter().collect()));
                i = end + 1;
            }
            c if c.is_ascii_digit() || c == '.' => {
                let start = i;
                while i < cs.len() && (cs[i].is_ascii_digit() || cs[i] == '.') {
                    i += 1;
                }
                // An exponent, as in 1e-3.
                if i < cs.len() && (cs[i] == 'e' || cs[i] == 'E') {
                    let mark = i;
                    i += 1;
                    if i < cs.len() && (cs[i] == '+' || cs[i] == '-') {
                        i += 1;
                    }
                    if i < cs.len() && cs[i].is_ascii_digit() {
                        while i < cs.len() && cs[i].is_ascii_digit() {
                            i += 1;
                        }
                    } else {
                        i = mark;
                    }
                }
                let text: String = cs[start..i].iter().collect();
                let v = text.parse::<f64>().map_err(|_| CoreError::Invalid(format!("'{text}' is not a number")))?;
                out.push(Token::Num(v));
            }
            c if c.is_alphabetic() || c == '_' => {
                let start = i;
                while i < cs.len() && (cs[i].is_alphanumeric() || cs[i] == '_' || cs[i] == '.') {
                    i += 1;
                }
                out.push(Token::Name(cs[start..i].iter().collect()));
            }
            _ => return Err(CoreError::Invalid(format!("'{c}' has no meaning in a formula"))),
        }
    }
    Ok(out)
}

struct Parser<'a> {
    tokens: &'a [Token],
    at: usize,
    columns: Vec<String>,
    known: &'a [String],
}

impl<'a> Parser<'a> {
    fn peek(&self) -> Option<&Token> {
        self.tokens.get(self.at)
    }

    fn eat(&mut self, t: &Token) -> bool {
        if self.peek() == Some(t) {
            self.at += 1;
            true
        } else {
            false
        }
    }

    /// `a + b - c`
    fn expr(&mut self) -> Result<Node, CoreError> {
        let mut lhs = self.term()?;
        while let Some(Token::Op(c @ ('+' | '-'))) = self.peek() {
            let op = if *c == '+' { Op::Add } else { Op::Sub };
            self.at += 1;
            let rhs = self.term()?;
            lhs = Node::Binary { op, lhs: Box::new(lhs), rhs: Box::new(rhs) };
        }
        Ok(lhs)
    }

    /// `a * b / c`
    fn term(&mut self) -> Result<Node, CoreError> {
        let mut lhs = self.unary()?;
        while let Some(Token::Op(c @ ('*' | '/'))) = self.peek() {
            let op = if *c == '*' { Op::Mul } else { Op::Div };
            self.at += 1;
            let rhs = self.unary()?;
            lhs = Node::Binary { op, lhs: Box::new(lhs), rhs: Box::new(rhs) };
        }
        Ok(lhs)
    }

    fn unary(&mut self) -> Result<Node, CoreError> {
        if self.eat(&Token::Op('-')) {
            return Ok(Node::Neg(Box::new(self.unary()?)));
        }
        let _ = self.eat(&Token::Op('+'));
        self.power()
    }

    /// `a ^ b`, which binds tighter than multiplication and groups to the right.
    fn power(&mut self) -> Result<Node, CoreError> {
        let base = self.atom()?;
        if self.eat(&Token::Op('^')) {
            let exp = self.unary()?;
            return Ok(Node::Binary { op: Op::Pow, lhs: Box::new(base), rhs: Box::new(exp) });
        }
        Ok(base)
    }

    fn atom(&mut self) -> Result<Node, CoreError> {
        match self.peek().cloned() {
            Some(Token::Num(v)) => {
                self.at += 1;
                Ok(Node::Number(v))
            }
            Some(Token::Open) => {
                self.at += 1;
                let inner = self.expr()?;
                if !self.eat(&Token::Close) {
                    return Err(CoreError::Invalid("a ( is never closed".into()));
                }
                Ok(inner)
            }
            Some(Token::Name(name)) => {
                self.at += 1;
                if self.peek() == Some(&Token::Open) {
                    if let Some(f) = Func::named(&name.to_lowercase()) {
                        self.at += 1;
                        let mut args = vec![self.expr()?];
                        while self.eat(&Token::Comma) {
                            args.push(self.expr()?);
                        }
                        if !self.eat(&Token::Close) {
                            return Err(CoreError::Invalid(format!("{name}( is never closed")));
                        }
                        let (lo, hi) = f.arity();
                        if args.len() < lo || args.len() > hi {
                            return Err(CoreError::Invalid(match (lo, hi) {
                                (a, b) if a == b => format!("{} takes {a} argument(s), not {}", f.name(), args.len()),
                                (a, _) => format!("{} takes at least {a} arguments, not {}", f.name(), args.len()),
                            }));
                        }
                        return Ok(Node::Call { f, args });
                    }
                    return Err(CoreError::Invalid(format!("there is no function called '{name}' ({})", function_signatures())));
                }
                Ok(Node::Column(self.column(&name)?))
            }
            Some(t) => Err(CoreError::Invalid(format!("a formula cannot start a value with {}", describe(&t)))),
            None => Err(CoreError::Invalid("the formula stops early; something is missing after the last operator".into())),
        }
    }

    /// The index of a column, checked against the table so a typo is caught here rather
    /// than becoming a column of blanks.
    fn column(&mut self, name: &str) -> Result<usize, CoreError> {
        let found = self
            .known
            .iter()
            .find(|c| c.as_str() == name)
            .or_else(|| self.known.iter().find(|c| c.eq_ignore_ascii_case(name)))
            .ok_or_else(|| {
                CoreError::Invalid(format!("there is no column called '{name}' (columns: {})", self.known.join(", ")))
            })?
            .clone();
        Ok(match self.columns.iter().position(|c| *c == found) {
            Some(i) => i,
            None => {
                self.columns.push(found);
                self.columns.len() - 1
            }
        })
    }
}

fn describe(t: &Token) -> String {
    match t {
        Token::Num(v) => format!("the number {v}"),
        Token::Name(n) => format!("'{n}'"),
        Token::Op(c) => format!("'{c}'"),
        Token::Open => "'('".to_string(),
        Token::Close => "')'".to_string(),
        Token::Comma => "','".to_string(),
    }
}

impl Formula {
    /// Parses a formula against the columns of `table`, so an unknown name is reported
    /// now rather than producing a column of blanks.
    pub fn parse(text: &str, table: &DataTable) -> Result<Formula, CoreError> {
        if text.trim().is_empty() {
            return Err(CoreError::Invalid("the formula is empty".into()));
        }
        let known: Vec<String> = table.columns.iter().map(|c| c.name.clone()).collect();
        let tokens = lex(text)?;
        let mut p = Parser { tokens: &tokens, at: 0, columns: Vec::new(), known: &known };
        let root = p.expr()?;
        if p.at < tokens.len() {
            return Err(CoreError::Invalid(format!("the formula goes on after it is complete, at {}", describe(&tokens[p.at]))));
        }
        Ok(Formula { text: text.to_string(), root, columns: p.columns })
    }

    pub fn text(&self) -> &str {
        &self.text
    }

    /// The columns it reads. A data edit only has to recompute formulas naming the column
    /// that changed.
    pub fn columns(&self) -> &[String] {
        &self.columns
    }

    /// The formula over every row of `table`. A row whose inputs are missing, or whose
    /// arithmetic has no answer, comes out missing.
    pub fn values(&self, table: &DataTable) -> Result<Vec<Option<f64>>, CoreError> {
        // Resolved once, not once per row.
        let cols: Vec<&crate::table::Column> = self
            .columns
            .iter()
            .map(|n| table.column(n).ok_or_else(|| CoreError::Invalid(format!("there is no column called '{n}' any more"))))
            .collect::<Result<_, _>>()?;
        for (c, name) in cols.iter().zip(&self.columns) {
            if c.kind() != crate::table::ColumnKind::Numeric {
                return Err(CoreError::Invalid(format!(
                    "'{name}' is {} and a formula can only do arithmetic on numbers",
                    c.kind().label().to_lowercase()
                )));
            }
        }
        Ok((0..table.nrows).map(|r| eval(&self.root, &cols, r).filter(|v| v.is_finite())).collect())
    }
}

/// `None` at the first missing input or unanswerable step, which then carries all the way
/// out: a blank cell is "not measured", not zero.
fn eval(node: &Node, cols: &[&crate::table::Column], row: usize) -> Option<f64> {
    Some(match node {
        Node::Number(v) => *v,
        Node::Column(i) => cols[*i].number(row)?,
        Node::Neg(inner) => -eval(inner, cols, row)?,
        Node::Binary { op, lhs, rhs } => {
            let (a, b) = (eval(lhs, cols, row)?, eval(rhs, cols, row)?);
            match op {
                Op::Add => a + b,
                Op::Sub => a - b,
                Op::Mul => a * b,
                Op::Div => a / b,
                Op::Pow => a.powf(b),
            }
        }
        Node::Call { f, args } => {
            let a = eval(&args[0], cols, row)?;
            match f {
                Func::Log10 => a.log10(),
                Func::Log2 => a.log2(),
                Func::Ln => a.ln(),
                // log(x, 10) has to agree with log10(x): the general form is ln x / ln b,
                // which lands a hair under 3 for log(1000, 10).
                Func::Log => {
                    let b = eval(&args[1], cols, row)?;
                    if b == 10.0 {
                        a.log10()
                    } else if b == 2.0 {
                        a.log2()
                    } else {
                        a.log(b)
                    }
                }
                Func::Exp => a.exp(),
                Func::Sqrt => a.sqrt(),
                Func::Abs => a.abs(),
                Func::Round => a.round(),
                Func::Floor => a.floor(),
                Func::Ceil => a.ceil(),
                Func::Min | Func::Max => {
                    let mut acc = a;
                    for arg in &args[1..] {
                        let v = eval(arg, cols, row)?;
                        acc = if *f == Func::Min { acc.min(v) } else { acc.max(v) };
                    }
                    acc
                }
            }
        }
    })
}

/// A name for a column computed from `formula`, short enough to read on a graph axis:
/// the formula itself when it is brief, else the function and what it was applied to.
pub fn suggested_name(formula: &Formula) -> String {
    let t = formula.text.trim();
    if t.len() <= 24 {
        return t.to_string();
    }
    let mut out = String::new();
    let _ = write!(out, "{}", formula.columns.join(COMBINE_SEP));
    if out.is_empty() || out.len() > 24 {
        "Computed".to_string()
    } else {
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::table::Column;

    fn table() -> DataTable {
        let mut t = DataTable::new("T1", "t");
        t.add_column(Column::numeric("A", vec![Some(1.0), Some(2.0), None, Some(0.0)]), None).unwrap();
        t.add_column(Column::numeric("B", vec![Some(10.0), Some(0.0), Some(5.0), Some(4.0)]), None).unwrap();
        t.add_column(Column::numeric("Tumor weight", vec![Some(100.0), Some(1000.0), Some(10.0), Some(-1.0)]), None).unwrap();
        t.add_column(Column::text("Name", vec![Some("x".into()); 4]), None).unwrap();
        t
    }

    fn vals(src: &str) -> Vec<Option<f64>> {
        let t = table();
        Formula::parse(src, &t).unwrap().values(&t).unwrap()
    }

    #[test]
    fn arithmetic_follows_the_usual_precedence() {
        assert_eq!(vals("1 + 2 * 3"), vec![Some(7.0); 4]);
        assert_eq!(vals("(1 + 2) * 3"), vec![Some(9.0); 4]);
        assert_eq!(vals("2 ^ 3 ^ 2"), vec![Some(512.0); 4], "powers group to the right");
        assert_eq!(vals("-2 ^ 2"), vec![Some(-4.0); 4], "the minus applies to the power");
        assert_eq!(vals("1e-3"), vec![Some(0.001); 4]);
    }

    #[test]
    fn columns_are_read_by_name_including_awkward_ones() {
        assert_eq!(vals("A + B"), vec![Some(11.0), Some(2.0), None, Some(4.0)]);
        assert_eq!(vals("[Tumor weight] / 10"), vec![Some(10.0), Some(100.0), Some(1.0), Some(-0.1)]);
        assert_eq!(vals("a + b"), vec![Some(11.0), Some(2.0), None, Some(4.0)], "names match whatever the case");
    }

    /// The point of the whole thing: a row that was never measured must not come out as a
    /// number, and neither must one arithmetic cannot answer.
    #[test]
    fn missing_and_unanswerable_rows_stay_blank() {
        assert_eq!(vals("A * 2")[2], None, "a missing input gives a missing result");
        assert_eq!(vals("B / A")[3], None, "dividing by zero is not infinity");
        assert_eq!(vals("log10([Tumor weight])")[3], None, "the log of a negative number");
        assert_eq!(vals("log10(A)")[3], None, "the log of zero");
        assert_eq!(vals("sqrt([Tumor weight])")[3], None);
    }

    #[test]
    fn the_functions_do_what_they_say() {
        assert_eq!(vals("log10([Tumor weight])")[1], Some(3.0));
        assert_eq!(vals("log2(B)")[0], Some(10.0f64.log2()));
        assert_eq!(vals("log([Tumor weight], 10)")[1], Some(3.0));
        assert_eq!(vals("min(A, B)"), vec![Some(1.0), Some(0.0), None, Some(0.0)]);
        assert_eq!(vals("max(A, B, 7)"), vec![Some(10.0), Some(7.0), None, Some(7.0)]);
        assert_eq!(vals("round(B / 3)")[0], Some(3.0));
        // The pseudocount that makes a column with zeros fit on a log axis.
        assert_eq!(vals("log10(A + 1)"), vec![Some(2.0f64.log10()), Some(3.0f64.log10()), None, Some(0.0)]);
    }

    #[test]
    fn a_formula_knows_which_columns_it_reads() {
        let t = table();
        let f = Formula::parse("(A - B) / B * 100", &t).unwrap();
        assert_eq!(f.columns(), ["A", "B"], "in the order they appear, each once");
        assert_eq!(Formula::parse("log10([Tumor weight])", &t).unwrap().columns(), ["Tumor weight"]);
    }

    #[test]
    fn mistakes_are_explained_rather_than_guessed_at() {
        let t = table();
        let err = |s: &str| Formula::parse(s, &t).unwrap_err().to_string();
        assert!(err("A + Missing").contains("no column called 'Missing'"), "{}", err("A + Missing"));
        assert!(err("A + Missing").contains("Tumor weight"), "it lists what there is");
        assert!(err("nope(A)").contains("no function called 'nope'"));
        assert!(err("A +").contains("stops early"));
        assert!(err("(A + B").contains("never closed"));
        assert!(err("A B").contains("goes on after it is complete"));
        assert!(err("").contains("empty"));
        assert!(err("log(A)").contains("takes 2 argument"));
        assert!(err("A $ B").contains("no meaning"));
        // A formula can only do arithmetic, so a text column is refused with a reason.
        assert!(Formula::parse("Name + 1", &t).unwrap().values(&t).unwrap_err().to_string().contains("only do arithmetic"));
    }
}
