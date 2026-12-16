package propose

import (
	"strings"
	"testing"
)

func shape() any {
	return map[string]any{
		"slices": []any{map[string]any{"statement": "s", "source": "reviews:ready"}},
	}
}

// A fenced answer is still an answer, and a missing key is named rather than
// called invalid.
func TestAFencedAnswerParsesAndAMissingKeyIsNamed(t *testing.T) {
	fenced := "```json\n{\"slices\":[{\"statement\":\"a slice\",\"source\":\"reviews:ready\"}]}\n```"
	if _, reason := Parse(fenced, shape()); reason != "" {
		t.Fatalf("a fenced answer was refused: %s", reason)
	}
	missing := `{"slices":[{"statement":"a slice"}]}`
	_, reason := Parse(missing, shape())
	if !strings.Contains(reason, "slices.0.source") {
		t.Errorf("the refusal does not name the missing key: %s", reason)
	}
	if _, reason := Parse("no json here", shape()); !strings.Contains(reason, "not JSON") {
		t.Errorf("prose was not refused as prose: %s", reason)
	}
}

// One repair is allowed: the second question carries the reason, and after it
// the answer is refused rather than asked again.
func TestOneRepairIsAllowedAndNoMore(t *testing.T) {
	calls := 0
	prompts := []string{}
	good := `{"slices":[{"statement":"a slice","source":"reviews:ready"}]}`
	answer := func(prompt string) (string, bool) {
		calls++
		prompts = append(prompts, prompt)
		if calls == 1 {
			return `{"slices":[{"statement":"no source"}]}`, true
		}
		return good, true
	}
	document, err := Ask(answer, Proposal{Ask: "propose", Shape: shape(), Input: map[string]any{"bet": "b"}})
	if err != nil {
		t.Fatalf("ask: %v", err)
	}
	if calls != 2 {
		t.Fatalf("the model was asked %d time(s), want one question and one repair", calls)
	}
	if !strings.Contains(prompts[1], "Your previous answer to this question was refused") {
		t.Errorf("the repair does not carry the reason:\n%s", prompts[1])
	}
	if len(document["slices"].([]any)) != 1 {
		t.Errorf("the accepted answer is %v", document)
	}

	stubborn := func(string) (string, bool) { return `{"other":1}`, true }
	if _, err := Ask(stubborn, Proposal{Ask: "propose", Shape: shape()}); err == nil {
		t.Fatal("an answer refused twice was accepted")
	} else if !strings.Contains(err.Error(), "refused twice") {
		t.Errorf("the refusal does not say what happened: %v", err)
	}
}

// A miss without a live call is unproven, never a guess: there is no answer to
// repair, and asking again would spend money to learn the same thing.
func TestAMissIsUnprovenRatherThanARetry(t *testing.T) {
	calls := 0
	answer := func(string) (string, bool) { calls++; return "", false }
	if _, err := Ask(answer, Proposal{Ask: "propose", Shape: shape()}); err == nil {
		t.Fatal("a miss was accepted as an answer")
	}
	if calls != 1 {
		t.Errorf("a miss was asked %d time(s): a miss is not repairable", calls)
	}
}
