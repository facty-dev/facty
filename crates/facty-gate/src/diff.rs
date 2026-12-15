//! The diff grammar: what a unified diff says, and whether it parses.
//!
//! This is the layer below the verdict. Nothing here knows about rules or
//! ontology — it answers what a changeset contains and whether its brackets
//! close, which is the only question R9 asks.

use crate::{CLOSE, OPEN};

/// Where the scanner is. One value rather than three parallel flags, so the
/// combinations that cannot happen cannot be built.
#[derive(Clone, Copy, PartialEq, Debug)]
enum Scan {
    Code,
    LineComment,
    /// `/* ... */`. Rust block comments nest, so this carries depth.
    BlockComment(usize),
    /// A quoted string. `width` is 3 for Python's triple quotes; `escapes` is
    /// false for languages that take backslashes literally inside a string.
    Quoted {
        close: char,
        width: usize,
        escapes: bool,
    },
    /// A Rust raw string, `r#"..."#`. `hashes` is how many `#` close it, and
    /// nothing inside is escaped.
    Raw {
        hashes: usize,
    },
}

/// The net bracket balance of `lines`, counting only the brackets a reader of
/// that language would see: those outside strings and comments.
///
/// Zero means the brackets close. This answers one question and no other —
/// whether the changeset parses — so it does not try to build a syntax tree.
///
/// It scans characters, never byte offsets, so a diff carrying an em-dash
/// behaves exactly like an ASCII one.
pub(crate) fn balance(lang: &str, lines: &[String]) -> i32 {
    let text = lines.join("\n");
    let chars: Vec<char> = text.chars().collect();
    let mut state = Scan::Code;
    let mut balance = 0i32;
    let mut i = 0usize;

    while i < chars.len() {
        let step = step(state, lang, &chars, i);
        state = step.state;
        balance += step.delta;
        i += step.consumed;
    }
    balance
}

/// One character of scanning: where the scan moves to, how many characters it
/// consumed, and how much the bracket count changes.
struct Step {
    state: Scan,
    consumed: usize,
    delta: i32,
}

impl Step {
    /// A step that changes nothing but the position.
    fn stay(state: Scan) -> Step {
        Step {
            state,
            consumed: 1,
            delta: 0,
        }
    }

    fn move_to(state: Scan, consumed: usize) -> Step {
        Step {
            state,
            consumed,
            delta: 0,
        }
    }
}

/// Each state answers the same question, so the loop above never has to know
/// what any of them mean.
fn step(state: Scan, lang: &str, chars: &[char], i: usize) -> Step {
    match state {
        Scan::Code => code_step(lang, chars, i),
        Scan::LineComment => line_comment_step(chars, i),
        Scan::BlockComment(depth) => block_comment_step(lang, chars, i, depth),
        Scan::Quoted {
            close,
            width,
            escapes,
        } => quoted_step(chars, i, close, width, escapes),
        Scan::Raw { hashes } => raw_step(chars, i, hashes),
    }
}

/// Code, where brackets count and an opener may start something else.
fn code_step(lang: &str, chars: &[char], i: usize) -> Step {
    let ch = chars[i];
    let next = at(chars, i + 1);
    let after = at(chars, i + 2);
    let ahead = at(chars, i + 3);

    if let Some((state, consumed)) = opener(lang, is_c_style(lang), ch, next, after, ahead) {
        return Step::move_to(state, consumed);
    }
    let delta = if OPEN.contains(ch) {
        1
    } else if CLOSE.contains(ch) {
        -1
    } else {
        0
    };
    Step {
        state: Scan::Code,
        consumed: 1,
        delta,
    }
}

fn line_comment_step(chars: &[char], i: usize) -> Step {
    match chars[i] == '\n' {
        true => Step::move_to(Scan::Code, 1),
        false => Step::stay(Scan::LineComment),
    }
}

fn block_comment_step(lang: &str, chars: &[char], i: usize, depth: usize) -> Step {
    let (ch, next) = (chars[i], at(chars, i + 1));
    if lang == "rust" && ch == '/' && next == '*' {
        return Step::move_to(Scan::BlockComment(depth + 1), 2);
    }
    if ch == '*' && next == '/' {
        let closed = if depth > 1 {
            Scan::BlockComment(depth - 1)
        } else {
            Scan::Code
        };
        return Step::move_to(closed, 2);
    }
    Step::stay(Scan::BlockComment(depth))
}

fn quoted_step(chars: &[char], i: usize, close: char, width: usize, escapes: bool) -> Step {
    let (ch, next, after) = (chars[i], at(chars, i + 1), at(chars, i + 2));
    let state = Scan::Quoted {
        close,
        width,
        escapes,
    };
    if width == 3 {
        return match ch == close && next == close && after == close {
            true => Step::move_to(Scan::Code, 3),
            false => Step::stay(state),
        };
    }
    if escapes && ch == '\\' {
        return Step::move_to(state, 2);
    }
    match ch == close {
        true => Step::move_to(Scan::Code, 1),
        false => Step::stay(state),
    }
}

fn raw_step(chars: &[char], i: usize, hashes: usize) -> Step {
    if chars[i] == '"' && closes_raw(&chars[i + 1..], hashes) {
        return Step::move_to(Scan::Code, 1 + hashes);
    }
    Step::stay(Scan::Raw { hashes })
}

/// The character at `i`, or a NUL past the end so callers need no bounds check.
fn at(chars: &[char], i: usize) -> char {
    chars.get(i).copied().unwrap_or('\0')
}

fn is_c_style(lang: &str) -> bool {
    matches!(lang, "js" | "rust" | "go")
}

/// Whether `ch` opens a comment, a raw string or a quoted string, and how many
/// characters that opener consumes.
fn opener(
    lang: &str,
    c_style: bool,
    ch: char,
    next: char,
    after: char,
    ahead: char,
) -> Option<(Scan, usize)> {
    comment_start(c_style, ch, next)
        .or_else(|| raw_start(lang, ch, next, after, ahead))
        .or_else(|| lifetime_or_char_literal(lang, ch, next, after))
        .or_else(|| quote_start(c_style, ch, next, after))
}

/// `//` and `/*`, or Python's `#`. Rust's `#` is an attribute, not a comment,
/// which is the whole reason the language is a parameter.
fn comment_start(c_style: bool, ch: char, next: char) -> Option<(Scan, usize)> {
    match (c_style, ch, next) {
        (true, '/', '/') => Some((Scan::LineComment, 2)),
        (true, '/', '*') => Some((Scan::BlockComment(1), 2)),
        (false, '#', _) => Some((Scan::LineComment, 1)),
        _ => None,
    }
}

/// `r#"` opening a Rust raw string. The hash count is how many close it.
fn raw_start(lang: &str, ch: char, next: char, after: char, ahead: char) -> Option<(Scan, usize)> {
    if lang != "rust" || ch != 'r' || next != '#' {
        return None;
    }
    let mut hashes = 0;
    for c in [next, after, ahead] {
        match c {
            '#' => hashes += 1,
            '"' => return Some((Scan::Raw { hashes }, hashes + 2)),
            _ => return None,
        }
    }
    None
}

/// In Rust a `'` is either a char literal, which opens a quote, or a lifetime,
/// which opens nothing. Returning `Scan::Code` for the lifetime is what keeps
/// `'a` from swallowing the code after it.
fn lifetime_or_char_literal(
    lang: &str,
    ch: char,
    next: char,
    after: char,
) -> Option<(Scan, usize)> {
    if lang != "rust" || ch != '\'' {
        return None;
    }
    let literal = next == '\\' || after == '\'';
    Some(match literal {
        true => (
            Scan::Quoted {
                close: '\'',
                width: 1,
                escapes: true,
            },
            1,
        ),
        false => (Scan::Code, 1),
    })
}

/// A quoted string, three wide for Python's triple quotes. Backticks take
/// backslashes literally, so they never escape.
fn quote_start(c_style: bool, ch: char, next: char, after: char) -> Option<(Scan, usize)> {
    if !matches!(ch, '"' | '\'' | '`') {
        return None;
    }
    let triple = !c_style && ch != '`' && next == ch && after == ch;
    Some((
        Scan::Quoted {
            close: ch,
            width: if triple { 3 } else { 1 },
            escapes: ch != '`',
        },
        if triple { 3 } else { 1 },
    ))
}

/// Whether the `hashes` characters after a quote are all `#`, closing a raw
/// string.
fn closes_raw(rest: &[char], hashes: usize) -> bool {
    rest.len() >= hashes && rest[..hashes].iter().all(|c| *c == '#')
}

#[cfg(test)]
mod balance_tests {
    use super::balance;

    fn b(lang: &str, text: &str) -> i32 {
        balance(lang, &[text.to_string()])
    }

    #[test]
    fn a_bracket_inside_a_string_does_not_count() {
        assert_eq!(b("rust", r#"let s = "}";"#), 0);
        assert_eq!(b("python", "s = '}'\n"), 0);
    }

    #[test]
    fn a_bracket_inside_a_comment_does_not_count() {
        assert_eq!(b("rust", "// }\nlet x = 1;"), 0);
        assert_eq!(b("python", "# }\nx = 1"), 0);
    }

    #[test]
    fn a_rust_block_comment_nests() {
        // The `}` sits inside two comment levels, so only `{` counts.
        assert_eq!(b("rust", "/* /* */ } */ let x = {"), 1);
    }

    #[test]
    fn a_rust_raw_string_is_not_code() {
        assert_eq!(b("rust", r##"let s = r#"}"#;"##), 0);
        assert_eq!(b("rust", r###"let s = r##"}"##;"###), 0);
    }

    #[test]
    fn non_ascii_before_a_comment_does_not_derail_the_scan() {
        // `i` counts characters, so slicing by it used to mis-slice or panic.
        assert_eq!(b("rust", "let a = \"—\"; // }"), 0);
        assert_eq!(b("rust", "// — }\nlet x = 1;"), 0);
    }

    #[test]
    fn a_rust_lifetime_opens_no_string() {
        assert_eq!(b("rust", "fn f<'a>(x: &'a str) {"), 1);
        assert_eq!(b("rust", "char c = '}';"), 0);
    }

    #[test]
    fn a_single_lifetime_does_not_swallow_the_rest() {
        // One `'` only: if it opened a string, nothing would close it and the
        // brace would vanish. Two lifetimes would close each other and hide it.
        assert_eq!(b("rust", "fn f(x: &'a str) {"), 1);
    }

    #[test]
    fn an_unbalanced_changeset_is_reported() {
        assert_eq!(b("rust", "fn f() {"), 1);
        assert_eq!(b("rust", "}"), -1);
    }
}

/// One file's changed lines, in the two numberings a unified diff carries.
///
/// `added` counts positions in the post-patch file and `removed` in the pre-patch
/// one. They are different numbers on purpose: a symbol's span comes from the file
/// as it is now, and a deleted line is not in it.
#[derive(Debug, Clone, PartialEq)]
pub struct Touched {
    /// The post-patch path: the file a reader opens.
    pub path: String,
    /// Line numbers in the post-patch file that the patch adds.
    pub added: Vec<u32>,
    /// Line numbers in the pre-patch file that the patch takes away.
    pub removed: Vec<u32>,
}

impl Touched {
    /// Whether any added line falls in this inclusive range, which is how a symbol's
    /// span is matched against a change.
    pub fn touches(&self, start: u32, end: u32) -> bool {
        self.added
            .iter()
            .any(|line| (*line >= start) && (*line <= end))
    }
}

/// Every file the patch touches, with the line numbers on each side.
///
/// A hunk header is the only place the numbering comes from: `@@ -a,b +c,d @@` means
/// the old file resumes at `a` and the new one at `c`, and every following line
/// advances one of them. Anything that is not a hunk body is ignored, including the
/// `\ No newline at end of file` marker, which belongs to no line.
pub(crate) fn touched_lines(diff: &str) -> Vec<Touched> {
    let mut files: Vec<Touched> = Vec::new();
    let mut cursor = Cursor::default();
    for line in diff.lines() {
        if line.starts_with("diff --git") {
            files.push(Touched {
                path: line.split(" b/").last().unwrap_or(line).to_string(),
                added: Vec::new(),
                removed: Vec::new(),
            });
            cursor.in_hunk = false;
        } else if line.starts_with("@@") {
            cursor.hunk(line);
        } else if cursor.in_hunk
            && let Some(file) = files.last_mut()
        {
            cursor.line(line, file);
        }
    }
    files.retain(|file| !file.added.is_empty() || !file.removed.is_empty());
    files
}

/// Where in the two numberings the scan has reached.
#[derive(Default)]
struct Cursor {
    old: u32,
    new: u32,
    in_hunk: bool,
}

impl Cursor {
    /// Start counting from a hunk header, or stop if the header does not parse.
    fn hunk(&mut self, line: &str) {
        match hunk_header(line) {
            Some((old, new)) => {
                self.old = old;
                self.new = new;
                self.in_hunk = true;
            }
            None => self.in_hunk = false,
        }
    }

    /// Advance past one line of a hunk body, recording the one it belongs to.
    fn line(&mut self, line: &str, file: &mut Touched) {
        if line.starts_with("+++") || line.starts_with("---") {
            return;
        }
        match line.chars().next() {
            Some('+') => {
                file.added.push(self.new);
                self.new += 1;
            }
            Some('-') => {
                file.removed.push(self.old);
                self.old += 1;
            }
            Some(' ') => {
                self.old += 1;
                self.new += 1;
            }
            _ => {}
        }
    }
}

/// The two starting line numbers in `@@ -a,b +c,d @@`.
fn hunk_header(line: &str) -> Option<(u32, u32)> {
    let body = line.trim_start_matches('@').trim();
    let mut parts = body.split_whitespace();
    let old = parts.next()?.trim_start_matches('-');
    let new = parts.next()?.trim_start_matches('+');
    let start = |spec: &str| spec.split(',').next()?.parse::<u32>().ok();
    Some((start(old)?, start(new)?))
}

#[cfg(test)]
mod touched_tests {
    use super::*;

    const PATCH: &str = "diff --git a/src/lib.rs b/src/lib.rs\n\
                         --- a/src/lib.rs\n\
                         +++ b/src/lib.rs\n\
                         @@ -10,3 +10,4 @@\n\
                         \x20line ten\n\
                         -line eleven\n\
                         +line eleven, edited\n\
                         +line twelve, added\n\
                         \x20line thirteen\n";

    /// Two numberings, because a symbol's span is read from the file as it is now and
    /// a deleted line is not in it.
    #[test]
    fn a_patch_gives_both_numberings() {
        let files = touched_lines(PATCH);
        assert_eq!(files.len(), 1);
        assert_eq!(files[0].path, "src/lib.rs");
        assert_eq!(files[0].added, vec![11, 12], "post-patch lines");
        assert_eq!(files[0].removed, vec![11], "pre-patch lines");
    }

    /// The span match is inclusive and per line, which is how a hunk lands on a
    /// symbol rather than on a file.
    #[test]
    fn a_range_is_touched_only_by_a_line_inside_it() {
        let files = touched_lines(PATCH);
        assert!(files[0].touches(9, 11));
        assert!(files[0].touches(12, 20));
        assert!(!files[0].touches(1, 8));
    }

    /// A file with no hunks is not a change, and a header that does not parse is not
    /// a crash: a patch that says nothing is a patch that touched nothing.
    #[test]
    fn a_rename_with_no_lines_is_not_a_touched_file() {
        let files = touched_lines("diff --git a/old.rs b/new.rs\nsimilarity index 100%\n");
        assert!(files.is_empty());
        assert!(touched_lines("@@ nonsense @@\n+orphan\n").is_empty());
    }
}
