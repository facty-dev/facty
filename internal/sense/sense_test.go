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
