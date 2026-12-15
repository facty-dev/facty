package gate

import "strings"

// The diff grammar, and whether it parses.
//
// This is the layer below the verdict. Nothing here knows about rules or the
// ontology: it answers what a changeset contains and whether its brackets
// close, which is the only question the unparseable-changeset claim asks. It
// scans characters rather than bytes, so a diff carrying an em-dash behaves
// exactly like an ASCII one.

// CodeExt are the extensions whose delimiters are scanned.
var CodeExt = []string{".js", ".mjs", ".cjs", ".ts", ".jsx", ".tsx", ".py", ".go", ".rs"}

const openers = "([{"
const closers = ")]}"

type scanKind int

const (
	scanCode scanKind = iota
	scanLineComment
	scanBlockComment
	scanQuoted
	scanRaw
)

// scanState is where the scanner is: one value rather than five parallel
// flags, so the combinations that cannot happen cannot be built.
type scanState struct {
	kind    scanKind
	depth   int
	closer  rune
	width   int
	escapes bool
	hashes  int
}

type step struct {
	state    scanState
	consumed int
	delta    int
}

// Balance is the net bracket count of the lines, counting only the brackets a
// reader of that language would see: those outside strings and comments. Zero
// means the brackets close. It answers one question and no other.
func Balance(lang string, lines []string) int {
	chars := []rune(strings.Join(lines, "\n"))
	state := scanState{kind: scanCode}
	balance := 0
	for i := 0; i < len(chars); {
		s := next(state, lang, chars, i)
		state = s.state
		balance += s.delta
		i += s.consumed
	}
	return balance
}

// DelimiterBalance is the same question asked of a whole text.
func DelimiterBalance(lang, text string) int {
	return Balance(lang, strings.Split(text, "\n"))
}

func next(state scanState, lang string, chars []rune, i int) step {
	switch state.kind {
	case scanLineComment:
		return lineCommentStep(chars, i)
	case scanBlockComment:
		return blockCommentStep(lang, chars, i, state.depth)
	case scanQuoted:
		return quotedStep(chars, i, state)
	case scanRaw:
		return rawStep(chars, i, state.hashes)
	}
	return codeStep(lang, chars, i)
}

// codeStep is code, where brackets count and an opener may start something
// else.
func codeStep(lang string, chars []rune, i int) step {
	ch := chars[i]
	nxt := at(chars, i+1)
	after := at(chars, i+2)
	ahead := at(chars, i+3)
	if opened, consumed, ok := opener(lang, isCStyle(lang), ch, nxt, after, ahead); ok {
		return step{state: opened, consumed: consumed}
	}
	delta := 0
	if strings.ContainsRune(openers, ch) {
		delta = 1
	} else if strings.ContainsRune(closers, ch) {
		delta = -1
	}
	return step{state: scanState{kind: scanCode}, consumed: 1, delta: delta}
}

func lineCommentStep(chars []rune, i int) step {
	if chars[i] == '\n' {
		return step{state: scanState{kind: scanCode}, consumed: 1}
	}
	return step{state: scanState{kind: scanLineComment}, consumed: 1}
}

func blockCommentStep(lang string, chars []rune, i int, depth int) step {
	ch, nxt := chars[i], at(chars, i+1)
	// Rust block comments nest, so the depth is carried.
	if lang == "rust" && ch == '/' && nxt == '*' {
		return step{state: scanState{kind: scanBlockComment, depth: depth + 1}, consumed: 2}
	}
	if ch == '*' && nxt == '/' {
		if depth > 1 {
			return step{state: scanState{kind: scanBlockComment, depth: depth - 1}, consumed: 2}
		}
		return step{state: scanState{kind: scanCode}, consumed: 2}
	}
	return step{state: scanState{kind: scanBlockComment, depth: depth}, consumed: 1}
}

func quotedStep(chars []rune, i int, state scanState) step {
	ch, nxt, after := chars[i], at(chars, i+1), at(chars, i+2)
	if state.width == 3 {
		if ch == state.closer && nxt == state.closer && after == state.closer {
			return step{state: scanState{kind: scanCode}, consumed: 3}
		}
		return step{state: state, consumed: 1}
	}
	if state.escapes && ch == '\\' {
		return step{state: state, consumed: 2}
	}
	if ch == state.closer {
		return step{state: scanState{kind: scanCode}, consumed: 1}
	}
	return step{state: state, consumed: 1}
}

func rawStep(chars []rune, i int, hashes int) step {
	if chars[i] == '"' && closesRaw(chars[i+1:], hashes) {
		return step{state: scanState{kind: scanCode}, consumed: 1 + hashes}
	}
	return step{state: scanState{kind: scanRaw, hashes: hashes}, consumed: 1}
}

// at is the character at i, or NUL past the end so callers need no bounds check.
func at(chars []rune, i int) rune {
	if i >= 0 && i < len(chars) {
		return chars[i]
	}
	return 0
}

func isCStyle(lang string) bool {
	return lang == "js" || lang == "rust" || lang == "go"
}

// opener says whether the character opens a comment, a raw string or a quoted
// string, and how many characters that opener consumes.
func opener(lang string, cStyle bool, ch, nxt, after, ahead rune) (scanState, int, bool) {
	if s, n, ok := commentStart(cStyle, ch, nxt); ok {
		return s, n, true
	}
	if s, n, ok := rawStart(lang, ch, nxt, after, ahead); ok {
		return s, n, true
	}
	if s, n, ok := lifetimeOrCharLiteral(lang, ch, nxt, after); ok {
		return s, n, true
	}
	return quoteStart(cStyle, ch, nxt, after)
}

// commentStart is `//` and `/*`, or Python's `#`. Rust's `#` is an attribute,
// not a comment, which is the whole reason the language is a parameter.
func commentStart(cStyle bool, ch, nxt rune) (scanState, int, bool) {
	if cStyle && ch == '/' && nxt == '/' {
		return scanState{kind: scanLineComment}, 2, true
	}
	if cStyle && ch == '/' && nxt == '*' {
		return scanState{kind: scanBlockComment, depth: 1}, 2, true
	}
	if !cStyle && ch == '#' {
		return scanState{kind: scanLineComment}, 1, true
	}
	return scanState{}, 0, false
}

// rawStart is `r#"` opening a Rust raw string. The hash count says how many
// close it.
func rawStart(lang string, ch, nxt, after, ahead rune) (scanState, int, bool) {
	if lang != "rust" || ch != 'r' || nxt != '#' {
		return scanState{}, 0, false
	}
	hashes := 0
	for _, c := range []rune{nxt, after, ahead} {
		switch c {
		case '#':
			hashes++
		case '"':
			return scanState{kind: scanRaw, hashes: hashes}, hashes + 2, true
		default:
			return scanState{}, 0, false
		}
	}
	return scanState{}, 0, false
}

// lifetimeOrCharLiteral: in Rust a `'` is either a char literal, which opens a
// quote, or a lifetime, which opens nothing. Returning to code for the lifetime
// is what keeps `'a` from swallowing the code after it.
func lifetimeOrCharLiteral(lang string, ch, nxt, after rune) (scanState, int, bool) {
	if lang != "rust" || ch != '\'' {
		return scanState{}, 0, false
	}
	literal := nxt == '\\' || after == '\''
	if literal {
		return scanState{kind: scanQuoted, closer: '\'', width: 1, escapes: true}, 1, true
	}
	return scanState{kind: scanCode}, 1, true
}

// quoteStart is a quoted string, three wide for Python's triple quotes.
// Backticks take backslashes literally, so they never escape.
func quoteStart(cStyle bool, ch, nxt, after rune) (scanState, int, bool) {
	if ch != '"' && ch != '\'' && ch != '`' {
		return scanState{}, 0, false
	}
	triple := !cStyle && ch != '`' && nxt == ch && after == ch
	width := 1
	if triple {
		width = 3
	}
	return scanState{kind: scanQuoted, closer: ch, width: width, escapes: ch != '`'}, width, true
}

func closesRaw(rest []rune, hashes int) bool {
	if len(rest) < hashes {
		return false
	}
	for _, c := range rest[:hashes] {
		if c != '#' {
			return false
		}
	}
	return true
}

// FileDelta is one code file's added and deleted delimiter balance.
type FileDelta struct {
	Path    string `json:"path"`
	Added   int    `json:"added"`
	Deleted int    `json:"deleted"`
}

// Orphan is the mechanical signature of a half-deleted construct: the added
// lines carry more closers than openers, and the deleted lines do not account
// for the difference.
func (d FileDelta) Orphan() bool {
	return d.Added < 0 && d.Added != d.Deleted
}

// FileDeltas is per-file added and deleted delimiter deltas, over code files
// only.
func FileDeltas(diff string) []FileDelta {
	blocks := testBlocks(diff)
	var out []FileDelta
	for _, block := range blocks {
		firstLine := block
		if at := strings.IndexByte(block, '\n'); at >= 0 {
			firstLine = block[:at]
		}
		m := pathRe.FindStringSubmatch(firstLine)
		if m == nil {
			continue
		}
		path := m[1]
		if !isCodeFile(path) {
			continue
		}
		added, deleted := hunkLines(block)
		lang := langFor(path)
		out = append(out, FileDelta{
			Path:    path,
			Added:   Balance(lang, added),
			Deleted: Balance(lang, deleted),
		})
	}
	return out
}

// Orphans are the code files whose added lines orphan closers. The
// unparseable-changeset claim fires when this is non-empty.
func Orphans(diff string) []FileDelta {
	var out []FileDelta
	for _, delta := range FileDeltas(diff) {
		if delta.Orphan() {
			out = append(out, delta)
		}
	}
	return out
}

func hunkLines(block string) (added, deleted []string) {
	lines := strings.Split(block, "\n")
	if len(lines) > 0 {
		lines = lines[1:]
	}
	for _, line := range lines {
		if strings.HasPrefix(line, "+++") || strings.HasPrefix(line, "---") {
			continue
		}
		if rest, ok := strings.CutPrefix(line, "+"); ok {
			added = append(added, rest)
		} else if rest, ok := strings.CutPrefix(line, "-"); ok {
			deleted = append(deleted, rest)
		}
	}
	return added, deleted
}

func isCodeFile(path string) bool {
	for _, ext := range CodeExt {
		if strings.HasSuffix(path, ext) {
			return true
		}
	}
	return false
}

func langFor(path string) string {
	switch {
	case strings.HasSuffix(path, ".py"):
		return "py"
	case strings.HasSuffix(path, ".rs"):
		return "rust"
	}
	return "js"
}
