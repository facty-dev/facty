package interview

import (
	"encoding/json"
	"os"
	"path/filepath"
	"strings"
	"testing"

	"facty.dev/facty/internal/ontology"
	"facty.dev/facty/internal/strategy"
)

// A checkout with no tree is asked for the outcome first: the interview is how
// it gets a tree, so having none is the first turn rather than an error.
func TestAnEmptyCheckoutIsAskedForAnOutcome(t *testing.T) {
	feed, err := NextFeed(Ost, t.TempDir())
	if err != nil {
		t.Fatalf("feed: %v", err)
	}
	if feed.Slot != "goal.statement" {
		t.Fatalf("slot = %q, want goal.statement", feed.Slot)
	}
	if feed.Stage != "outcome" || feed.Header != "outcome" {
		t.Errorf("stage = %q, header = %q, want both outcome", feed.Stage, feed.Header)
	}
	if feed.AnswerWith == nil || feed.AnswerWith.CLI != "facty strategy goal-create" {
		t.Errorf("the feed does not say where the answer goes: %+v", feed.AnswerWith)
	}
}

// The measure is its own turn: an outcome with no measure cannot be missed, so
// it is asked before any problem.
func TestTheMeasureIsAskedBeforeAnyProblem(t *testing.T) {
	root := t.TempDir()
	saveTree(t, root, &strategy.Tree{
		Goal: strategy.Goal{Statement: "ship the gate"},
	})
	feed, err := NextFeed(Ost, root)
	if err != nil {
		t.Fatalf("feed: %v", err)
	}
	if feed.Slot != "goal.measure" {
		t.Fatalf("slot = %q, want goal.measure", feed.Slot)
	}
	if want := "Already answered: goal.statement."; !strings.Contains(feed.Context, want) {
		t.Errorf("context = %q, want it to end with %q", feed.Context, want)
	}
}

// A choice is recorded by what was built on it: the tree has no field for
// "which problem did you pick", so a choice is answered once a bet exists
// beneath one, and the feed offers the problems as options rather than asking
// somebody to type an id from memory.
func TestAChoiceIsRecordedByWhatWasBuiltOnIt(t *testing.T) {
	root := t.TempDir()
	tree := &strategy.Tree{
		Goal: strategy.Goal{Statement: "ship the gate", Measure: "a blocked change is caught"},
		Opportunities: []strategy.Opportunity{
			{ID: "OPP-1", Statement: "nobody reads the diff"},
			{ID: "OPP-2", Statement: "the suite is slow"},
		},
	}
	saveTree(t, root, tree)
	feed, err := NextFeed(Ost, root)
	if err != nil {
		t.Fatalf("feed: %v", err)
	}
	if feed.Slot != "chosen.problem" {
		t.Fatalf("slot = %q, want chosen.problem", feed.Slot)
	}
	if len(feed.Options) != 2 || feed.Options[0].Description != "OPP-1" {
		t.Errorf("options = %+v, want the problems", feed.Options)
	}
	tree.Solutions = []strategy.Solution{
		{ID: "SOL-1", Opportunity: "OPP-1", Statement: "comment on the pull request"},
	}
	saveTree(t, root, tree)
	feed, err = NextFeed(Ost, root)
	if err != nil {
		t.Fatalf("feed: %v", err)
	}
	if feed.Slot != "chosen.bet" {
		t.Fatalf("slot = %q, want chosen.bet once a bet exists", feed.Slot)
	}
	if len(feed.Options) != 1 || feed.Options[0].Description != "SOL-1" {
		t.Errorf("options = %+v, want the bets", feed.Options)
	}
}

// A stated tree is finished: the feed says so and names the slots, rather than
// asking a question nobody can answer.
func TestAnAnsweredInterviewSaysDone(t *testing.T) {
	root := t.TempDir()
	saveTree(t, root, &strategy.Tree{
		Goal:          strategy.Goal{Statement: "ship the gate", Measure: "a blocked change is caught"},
		Opportunities: []strategy.Opportunity{{ID: "OPP-1", Statement: "nobody reads the diff"}},
		Solutions:     []strategy.Solution{{ID: "SOL-1", Opportunity: "OPP-1", Statement: "comment on it"}},
		Experiments: []strategy.Experiment{{
			ID: "EXP-1", Solution: "SOL-1", Statement: "comment on one pull request",
			PassSignal: strategy.PassSignal{Measure: "reviews:blocked", Source: "reviews:blocked"},
		}},
	})
	feed, err := NextFeed(Ost, root)
	if err != nil {
		t.Fatalf("feed: %v", err)
	}
	if feed.Stage != "done" {
		t.Fatalf("stage = %q, want done (slot %q, question %q)", feed.Stage, feed.Slot, feed.Question)
	}
	if len(feed.Slots) == 0 {
		t.Error("a finished interview says nothing about what is stated")
	}
	if len(feed.Answered) != 0 {
		t.Errorf("a finished feed still carries a question's answered list: %v", feed.Answered)
	}
}

// The second kind reads its own artifact: the document's shape decides what is
// missing, and a checkout that never adopted one is asked from the first slot.
func TestTheOntologyQuestionFollowsTheDocument(t *testing.T) {
	empty := t.TempDir()
	feed, err := NextFeed(Ontology, empty)
	if err != nil {
		t.Fatalf("feed: %v", err)
	}
	if feed.Slot != "source.paths" {
		t.Fatalf("slot = %q, want source.paths on a checkout with no document", feed.Slot)
	}
	root := t.TempDir()
	writeDocument(t, root, `{"version":"1","repo":"r","source":{"path_pattern":"internal/**","language":""},
		"tests":{"path_pattern":"","framework":"","assertion_tokens":[]},"config":{"path_patterns":[]}}`)
	feed, err = NextFeed(Ontology, root)
	if err != nil {
		t.Fatalf("feed: %v", err)
	}
	if feed.Slot != "source.language" {
		t.Fatalf("slot = %q, want source.language once the paths are stated", feed.Slot)
	}
	if feed.Kind != string(Ontology) {
		t.Errorf("kind = %q, want ontology", feed.Kind)
	}
}

// Answering creates the document it is about, and the next question moves: an
// answer that writes nothing would be asked again forever.
func TestAnsweringCreatesTheDocumentItIsAbout(t *testing.T) {
	root := t.TempDir()
	out, err := Answer(Ontology, root, "source.paths", "{internal/**,cmd/**}")
	if err != nil {
		t.Fatalf("answer: %v", err)
	}
	if !strings.Contains(out, "source.paths") {
		t.Errorf("answer said %q", out)
	}
	onto, err := ontology.Load(filepath.Join(root, ".facty", "ontology.json"))
	if err != nil {
		t.Fatalf("the answer did not create the document: %v", err)
	}
	if onto.Source.PathPattern != "{internal/**,cmd/**}" {
		t.Errorf("source pattern = %q", onto.Source.PathPattern)
	}
	feed, err := NextFeed(Ontology, root)
	if err != nil {
		t.Fatalf("feed: %v", err)
	}
	if feed.Slot == "source.paths" {
		t.Fatal("the answered slot was asked again")
	}
}

// A list typed as one answer keeps a brace set whole: splitting inside it would
// turn one glob into two patterns that each match less.
func TestAnAssertionListKeepsABraceSetWhole(t *testing.T) {
	got := splitList(`t.Errorf, t.Fatalf {a,b}`)
	if len(got) != 3 || got[0] != "t.Errorf" || got[1] != "t.Fatalf" || got[2] != "{a,b}" {
		t.Fatalf("splitList = %v", got)
	}
}

// The tree's answers go through the operation that owns the edit, so an answer
// here is refused by naming it rather than writing a tree nobody validated.
func TestATreeSlotNamesTheOperationInsteadOfWriting(t *testing.T) {
	root := t.TempDir()
	_, err := Answer(Ost, root, "goal.statement", "an outcome")
	if err == nil {
		t.Fatal("a tree slot was written by the interview")
	}
	if !strings.Contains(err.Error(), "facty strategy goal-create") {
		t.Errorf("the refusal does not name the operation: %v", err)
	}
	if _, statErr := os.Stat(filepath.Join(root, strategy.TreePath)); statErr == nil {
		t.Error("the refusal wrote a tree")
	}
}

// The record closes a slot the artifact cannot say "never asked" about: a slot
// answered "there is nothing to say" is answered, and the interview moves on.
func TestTheRecordClosesASlotWithNone(t *testing.T) {
	root := t.TempDir()
	answers, err := LoadAnswers(root, Ontology)
	if err != nil {
		t.Fatalf("load: %v", err)
	}
	answers.SetNone("source.paths")
	if err := answers.Save(root); err != nil {
		t.Fatalf("save: %v", err)
	}
	onto := &ontology.Ontology{}
	if KnownOntologyWith(onto, answers)[0] != "source.paths" {
		t.Fatal("the record does not close the slot it holds")
	}
	reloaded, err := LoadAnswers(root, Ontology)
	if err != nil {
		t.Fatalf("reload: %v", err)
	}
	if !reloaded.States("source.paths") {
		t.Error("the record did not survive the write")
	}
}

// The chain is the engine's: same artifact, same bytes, and the row it picks
// has its prerequisites answered and its slot open — checked over a table
// rather than against one expected answer.
func TestTheChainPicksARowWhosePrerequisitesAreMet(t *testing.T) {
	first, err := NextFeed(Ost, t.TempDir())
	if err != nil {
		t.Fatalf("feed: %v", err)
	}
	second, err := NextFeed(Ost, t.TempDir())
	if err != nil {
		t.Fatalf("feed again: %v", err)
	}
	a, _ := json.Marshal(first)
	b, _ := json.Marshal(second)
	if string(a) != string(b) {
		t.Fatalf("the feed varied between runs:\n%s\n%s", a, b)
	}
	answered := []string{"goal.statement", "goal.measure"}
	question, ok := FirstUnanswered(ostQuestions, answered)
	if !ok {
		t.Fatal("no question with two slots answered")
	}
	for _, required := range question.Requires {
		if !has(answered, required) {
			t.Errorf("slot %q was asked with %q unanswered", question.Slot, required)
		}
	}
	if has(answered, question.Slot) {
		t.Errorf("slot %q was asked though it is answered", question.Slot)
	}
}

// The guided conversation asks, writes, and asks what the write opened; a
// refused answer is asked again rather than dropped, and an empty line is not
// an answer.
func TestTheGuideAsksWritesAndAsksAgain(t *testing.T) {
	root := t.TempDir()
	var out strings.Builder
	in := strings.NewReader("internal/**\n\ngo\n\n")
	if err := Guide(Ontology, root, in, &out); err != nil {
		t.Fatalf("guide: %v", err)
	}
	onto, err := ontology.Load(filepath.Join(root, ".facty", "ontology.json"))
	if err != nil {
		t.Fatalf("the guide wrote nothing: %v", err)
	}
	if onto.Source.PathPattern != "internal/**" {
		t.Errorf("source pattern = %q", onto.Source.PathPattern)
	}
	if onto.Source.Language != "go" {
		t.Errorf("language = %q, want the answer the empty line did not take", onto.Source.Language)
	}
	if !strings.Contains(out.String(), "Which paths hold the code?") {
		t.Errorf("the guide did not ask the question:\n%s", out.String())
	}
}

func saveTree(t *testing.T, root string, tree *strategy.Tree) {
	t.Helper()
	if err := os.MkdirAll(filepath.Join(root, "strategy"), 0o755); err != nil {
		t.Fatalf("mkdir: %v", err)
	}
	if err := tree.Save(root); err != nil {
		t.Fatalf("save tree: %v", err)
	}
}

func writeDocument(t *testing.T, root, document string) {
	t.Helper()
	path := filepath.Join(root, ".facty", "ontology.json")
	if err := os.MkdirAll(filepath.Dir(path), 0o755); err != nil {
		t.Fatalf("mkdir: %v", err)
	}
	if err := os.WriteFile(path, []byte(document), 0o644); err != nil {
		t.Fatalf("write document: %v", err)
	}
}
