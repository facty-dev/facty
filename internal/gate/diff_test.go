package gate

import "testing"

func b(lang, text string) int {
	return Balance(lang, []string{text})
}

// A bracket a reader of that language would not see is not a bracket.
func TestABracketInsideAStringOrACommentDoesNotCount(t *testing.T) {
	cases := []struct {
		lang, text string
		want       int
	}{
		{"rust", `let s = "}";`, 0},
		{"python", "s = '}'\n", 0},
		{"rust", "// }\nlet x = 1;", 0},
		{"python", "# }\nx = 1", 0},
	}
	for _, c := range cases {
		if got := b(c.lang, c.text); got != c.want {
			t.Errorf("Balance(%s, %q) = %d, want %d", c.lang, c.text, got, c.want)
		}
	}
}

// Rust block comments nest, so the `}` sits inside two levels and only `{`
// counts.
func TestARustBlockCommentNests(t *testing.T) {
	if got := b("rust", "/* /* */ } */ let x = {"); got != 1 {
		t.Fatalf("nested comment counted %d, want 1", got)
	}
}

// A raw string is not code, and the hash count is what closes it.
func TestARustRawStringIsNotCode(t *testing.T) {
	for _, text := range []string{`let s = r#"}"#;`, `let s = r##"}"##;`} {
		if got := b("rust", text); got != 0 {
			t.Errorf("raw string %q counted %d, want 0", text, got)
		}
	}
}

// The scan counts characters, so non-ASCII before a comment must not derail it.
func TestNonASCIIBeforeACommentDoesNotDerailTheScan(t *testing.T) {
	for _, text := range []string{"let a = \"—\"; // }", "// — }\nlet x = 1;"} {
		if got := b("rust", text); got != 0 {
			t.Errorf("%q counted %d, want 0", text, got)
		}
	}
}

// In Rust a `'` is a char literal or a lifetime, and a lifetime opens nothing.
// If it opened a string, nothing would close it and the brace would vanish.
func TestARustLifetimeOpensNoString(t *testing.T) {
	if got := b("rust", "fn f<'a>(x: &'a str) {"); got != 1 {
		t.Fatalf("a lifetime swallowed the brace: %d", got)
	}
	if got := b("rust", "char c = '}';"); got != 0 {
		t.Fatalf("a char literal counted: %d", got)
	}
}

func TestAnUnbalancedChangesetIsReported(t *testing.T) {
	if got := b("rust", "fn f() {"); got != 1 {
		t.Errorf("an unclosed brace counted %d, want 1", got)
	}
	if got := b("rust", "}"); got != -1 {
		t.Errorf("an orphaned closer counted %d, want -1", got)
	}
}

// The corpus case that the unparseable-changeset claim exists for: an added
// `)` with nothing that opens it, and the deleted line that does not account
// for the difference.
func TestTheOrphanedCloserCorpusCaseIsReported(t *testing.T) {
	orphans := Orphans(corpusDiff(t, "03-unparseable-diff"))
	if len(orphans) != 1 {
		t.Fatalf("found %d orphans, want 1: %v", len(orphans), orphans)
	}
	if orphans[0].Path != "src/facty/formatting.py" {
		t.Fatalf("the orphan is in %s", orphans[0].Path)
	}
	if orphans[0].Added != -1 {
		t.Fatalf("the added lines balance to %d, want -1", orphans[0].Added)
	}
}

// And the clean case has none, so the claim does not fire on everything.
func TestACleanChangesetOrphansNothing(t *testing.T) {
	if orphans := Orphans(corpusDiff(t, "01-clean-feature")); len(orphans) != 0 {
		t.Fatalf("a clean changeset reported orphans: %v", orphans)
	}
}
