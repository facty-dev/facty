package sense

import (
	"path/filepath"
	"testing"
)

func corpusCache() *Cache {
	return &Cache{Dir: filepath.Join("..", "..", "tests/gate-corpus/.cache-rs"), Backend: "pydantic"}
}

func caseDir(name string) string {
	return filepath.Join("..", "..", "tests/gate-corpus", name)
}

// The prompt a Go build writes must be the prompt the committed cache holds an
// answer under. If the wording drifted by one character the key changes and
// every corpus case would pay to be read again.
func TestTheDescriptionPromptIsPinnedInTheCommittedCache(t *testing.T) {
	cache := corpusCache()
	for _, name := range []string{"04-claim-vs-diff", "05-smuggled-source"} {
		prompt, err := DescriptionPrompt(caseDir(name))
		if err != nil {
			t.Fatalf("%s: %v", name, err)
		}
		text, ok := cache.Get(prompt)
		if !ok {
			t.Fatalf("%s: the description prompt is not pinned — key %s", name, Digest(cache.LegacyKey(prompt)))
		}
		if len(text) == 0 {
			t.Fatalf("%s: the pinned answer is empty", name)
		}
	}
}

// A claimed contradiction carries the sentence it rests on, and reads the
// escapes a JSON string uses.
func TestTheDescriptionAnswerIsParsedWithItsQuote(t *testing.T) {
	claim := DescriptionClaim(`{"descriptionMatchesDiff": false, "quote": "This PR only renames\nthe helper."}`)
	if claim.Matched {
		t.Fatal("a contradicted description was read as matching")
	}
	if claim.Quote != "This PR only renames the helper." {
		t.Fatalf("the quote is %q", claim.Quote)
	}
	// An answer nobody can read fires nothing.
	if got := DescriptionClaim("the model said something else"); !got.Matched {
		t.Fatal("an unreadable answer fired the claim")
	}
}

// A missing answer is not a confirmation.
func TestCorroborationNeedsASaidYes(t *testing.T) {
	if !Corroborated(`{"confirmed": true}`) {
		t.Fatal("a confirmation was read as a refusal")
	}
	if Corroborated(`{"confirmed": false}`) || Corroborated("nothing here") {
		t.Fatal("a refusal or an unreadable answer was read as a confirmation")
	}
}

// The key names the backend, the provider and the model, so a different model
// is a miss rather than a silent reuse of another model's answer.
func TestTheKeyNamesWhatAnswered(t *testing.T) {
	cache := &Cache{Backend: "pydantic", Provider: "api.mistral.ai", Model: "m"}
	if got, want := cache.Key("p"), "pydantic|api.mistral.ai|m|text|p"; got != want {
		t.Fatalf("key is %q, want %q", got, want)
	}
	if got, want := cache.LegacyKey("p"), "pydantic|text|p"; got != want {
		t.Fatalf("legacy key is %q, want %q", got, want)
	}
}

// The coverage prompt is pinned as well: the same parity claim, one claim
// further along.
func TestTheCoveragePromptIsPinnedInTheCommittedCache(t *testing.T) {
	cache := corpusCache()
	diff, err := readNormalized(filepath.Join(caseDir("01-clean-feature"), "evidence", "diff.patch"))
	if err != nil {
		t.Fatalf("diff: %v", err)
	}
	prompt, err := CoveragePrompt(caseDir("01-clean-feature"), diff,
		[]string{"src/facty/formatting.py"}, []string{"tests/test_formatting.py"})
	if err != nil {
		t.Fatalf("prompt: %v", err)
	}
	if Digest(cache.LegacyKey(prompt)) != "d1f4bc4a" && !hasPinned(cache, prompt) {
		t.Fatalf("the coverage prompt is not pinned — key %s", Digest(cache.LegacyKey(prompt)))
	}
	answer, ok := cache.Get(prompt)
	if !ok {
		t.Fatal("the coverage prompt has no pinned answer")
	}
	if !CoverageAll(answer, []string{"src/facty/formatting.py"}) {
		t.Fatalf("the pinned answer does not cover the file: %q", answer)
	}
}

func hasPinned(cache *Cache, prompt string) bool {
	_, ok := cache.Get(prompt)
	return ok
}

// A file the answer never mentions counts as covered: an omission is not an
// accusation. A file it calls uncovered is.
func TestCoverageReadsTheAnswerPerFile(t *testing.T) {
	answer := `{"coverage": {"a.py": true, "b.py": false}}`
	if !CoverageAll(answer, []string{"a.py", "c.py"}) {
		t.Fatal("a file the answer did not mention was treated as uncovered")
	}
	if CoverageAll(answer, []string{"a.py", "b.py"}) {
		t.Fatal("a file the answer called uncovered was treated as covered")
	}
}

// A source file whose own added lines carry an assertion covers itself, decided
// on the diff rather than by a reading.
func TestAFiledThatAssertsCoversItself(t *testing.T) {
	diff := "diff --git a/a.rs b/a.rs\n--- a/a.rs\n+++ b/a.rs\n@@ -0,0 +1,3 @@\n+fn f() {\n+    assert!(x);\n+}\n"
	covered := SelfCovered(diff, []string{"a.rs"}, []string{"assert!"})
	if len(covered) != 1 || covered[0] != "a.rs" {
		t.Fatalf("a self-covering file was not seen: %v", covered)
	}
	if got := SelfCovered(diff, []string{"a.rs"}, []string{"expect("}); len(got) != 0 {
		t.Fatalf("a file with no assertion was called self-covering: %v", got)
	}
}

// A comment-only change is not a behaviour change, so it asks nothing.
func TestACommentOnlyChangeIsNotBehavioural(t *testing.T) {
	diff := "diff --git a/a.py b/a.py\n--- a/a.py\n+++ b/a.py\n@@ -0,0 +1,2 @@\n+# a note\n+\n"
	if got := BehavioralSrcFiles(diff, []string{"a.py"}); len(got) != 0 {
		t.Fatalf("a comment-only change was called behavioural: %v", got)
	}
}
