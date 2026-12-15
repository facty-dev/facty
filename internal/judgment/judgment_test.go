package judgment

import (
	"strings"
	"testing"

	"facty.dev/facty/internal/model"
	"facty.dev/facty/internal/reasons"
)

// decision is built the way the gate builds one: from checks it settled, with
// the verdict left to follow. Nothing here states a verdict, because nothing
// gets to.
func decision(hollow, described bool) *Decision {
	hollowDetail := "1 test file(s), 3 assertion call(s)"
	if hollow {
		hollowDetail = "1 test file(s), 0 assertion call(s)"
	}
	describedDetail := "description matches the diff"
	if !described {
		describedDetail = "no API key, so the description was not read"
	}
	d := &Decision{
		Checks: []Check{
			{Rule: "hollow-test", Fired: hollow, Detail: hollowDetail, Evaluated: true},
			{Rule: "description-mismatch", Fired: false, Detail: describedDetail, Evaluated: described},
		},
		Trace: []string{"R1 examined the test files"},
	}
	d.FillSections(DefaultPolicy(), nil, nil, nil)
	return d
}

// A person reads the comment alone, so the comment has to be the whole document:
// ten numbered sections, in the order a judgment reads.
func TestBothRenderingsCarryAllTenSectionsInOrder(t *testing.T) {
	d := decision(false, true)
	comment := RenderComment(d, "")
	plain := RenderPlain(d)
	for nth, section := range SectionTable {
		numbered := itoa(nth+1) + " " + section.Heading
		if at := strings.Index(comment, numbered); at < 0 {
			t.Fatalf("the comment is missing section %d (%s):\n%s", nth, section.Heading, comment)
		}
		if at := strings.Index(plain, numbered); at < 0 {
			t.Fatalf("the terminal is missing section %d (%s):\n%s", nth, section.Heading, plain)
		}
	}
	// And in order, not merely present.
	last := -1
	for nth, section := range SectionTable {
		at := strings.Index(comment, itoa(nth+1)+" "+section.Heading)
		if at <= last {
			t.Fatalf("section %d (%s) is out of order in the comment", nth, section.Heading)
		}
		last = at
	}
}

// The proof that the renderers read sections and not the machine index. A
// decision carrying a reason but no section that explains it renders nothing
// about the reason.
func TestAReasonWithNoSectionBehindItIsNotRendered(t *testing.T) {
	d := &Decision{Verdict: "blocked", Reasons: []string{"hollow-test"}}
	comment := RenderComment(d, "")
	if strings.Contains(comment, "assert nothing") {
		t.Fatalf("the renderer is reading reasons, not sections:\n%s", comment)
	}
	if !strings.Contains(comment, "No claim applied to this change.") {
		t.Fatalf("an empty section says it is empty:\n%s", comment)
	}
}

// An empty section is a sentence, never an absent key.
func TestASectionWithNothingToSayStillSaysSomething(t *testing.T) {
	d := decision(false, true)
	comment := RenderComment(d, "")
	if !strings.Contains(comment, "none cited") {
		t.Fatalf("%s", comment)
	}
	if !strings.Contains(comment, "No source was weighed") {
		t.Fatalf("nothing was found, so nothing was believed:\n%s", comment)
	}
}

// A reader who wants to know what would change the verdict finds it in the
// analysis, named as evidence rather than as advice.
func TestAHeldClaimNamesTheFalsifierAndWhatHappened(t *testing.T) {
	comment := RenderComment(decision(false, false), "")
	for _, want := range []string{
		"would have been retired by",
		"an assertion call or a data entry",
		"Description matches the diff — not evaluated",
		"a description that says what the diff does",
	} {
		if !strings.Contains(comment, want) {
			t.Errorf("the comment does not carry %q:\n%s", want, comment)
		}
	}
}

// The verdict and the order are separate thoughts: what was concluded, then
// what follows. A pass recommends a merge; nothing concludes one.
func TestTheOrderFollowsFromTheVerdictAndNeverConcludesTheMerge(t *testing.T) {
	pass := RenderComment(decision(false, true), "")
	if !strings.Contains(pass, "recommend_merge") {
		t.Fatalf("%s", pass)
	}
	if strings.Contains(pass, "- merge on") {
		t.Fatalf("a pack may not conclude a merge:\n%s", pass)
	}
	blocked := RenderComment(decision(true, true), "")
	if !strings.Contains(blocked, "Merging is withheld") {
		t.Fatalf("a block says the merge is withheld:\n%s", blocked)
	}
	if strings.Contains(blocked, "recommend_merge") {
		t.Fatalf("and does not recommend what it withholds:\n%s", blocked)
	}
}

// A reader who is told no is owed the way to yes.
func TestABlockCarriesTheRemedyForEveryClaimThatDidNotHold(t *testing.T) {
	comment := RenderComment(decision(true, true), "")
	for _, want := range []string{
		"Merging is withheld",
		"Add real assertions",
		"Tests have real assertions — the remedy",
	} {
		if !strings.Contains(comment, want) {
			t.Errorf("the comment does not carry %q:\n%s", want, comment)
		}
	}
}

// The footer is the caller's context and never a section.
func TestTheFooterNamesTheRecordWithoutJoiningASection(t *testing.T) {
	d := decision(false, true)
	plain := RenderPlain(d)
	footer := "the record is at `.facty/reviews/x.json`"
	comment := RenderComment(d, footer)
	if strings.Contains(plain, ".facty/reviews/x.json") {
		t.Fatal("the footer leaked into the terminal rendering")
	}
	if !strings.Contains(comment, ".facty/reviews/x.json") {
		t.Fatal("the footer is missing from the comment")
	}
	lastSection := strings.Index(comment, itoa(len(SectionTable))+" "+SectionTable[9].Heading)
	if strings.LastIndex(comment, ".facty/reviews/x.json") <= lastSection {
		t.Fatal("the footer comes before the last section")
	}
}

// The whole document, byte for byte, as the Rust implementation renders it for
// a decision whose second claim could not be read. A golden render is the one
// test that catches a change of wording anywhere in the ten sections.
func TestTheUnevaluatedDecisionRendersAsPinned(t *testing.T) {
	got := RenderComment(decision(false, false), "")
	if got != goldenUnevaluated {
		t.Fatalf("the rendering changed:\n--- got ---\n%s\n--- want ---\n%s", got, goldenUnevaluated)
	}
}

const goldenUnevaluated = `## 1 Summary

- Not proven — the mechanical claims were settled, but a claim that needs a reading was never evaluated. Nothing merges on an unevaluated claim.

## 2 What I found

- Description matches the diff: no API key, so the description was not read — not established

## 3 What I had to decide

- Tests have real assertions — held
- Description matches the diff — not evaluated

## 4 The reasoning

- Tests have real assertions — 1 test file(s), 3 assertion call(s). It would have been retired by a changed test line that could fail — an assertion call or a data entry.
- Description matches the diff — no API key, so the description was not read. It would have been retired by a description that says what the diff does.

## 5 What I believed

No source was weighed, because nothing was found.

## 6 What came before

none cited

## 7 The verdict

- Not proven — a claim was never evaluated. Merging is withheld until it is.

## 8 What follows

- comment: a claim was never evaluated, so the comment says what could not be read
- add_label: so the review queue shows the verdict ` + "`unproven`" + ` without opening the comment

## 9 What it cost

- No model call: every claim was settled mechanically.

## 10 The trace

<details><summary>Full trace</summary>

- R1 examined the test files
</details>

`

// A counted fact is a note, and a note names its source.
func TestACountedFactIsANoteThatNamesItsSource(t *testing.T) {
	source := "diff"
	seven := 7.0
	d := &Decision{Checks: []Check{{Rule: "hollow-test", Fired: false, Detail: "no tests", Evaluated: true}}}
	d.FillSections(DefaultPolicy(), []model.Fact{{
		ID: "diff:changeset:test_files", Subject: "changeset", Predicate: "test_files",
		ValueNum: &seven, Source: &source,
	}}, nil, nil)
	found := false
	for _, line := range d.Sections()[1].Lines {
		if strings.Contains(line.Text, "7 test file(s) are touched (diff)") {
			found = true
		}
	}
	if !found {
		t.Fatalf("the counted fact is not a note with its source: %v", d.Sections()[1].Lines)
	}
}

func itoa(n int) string {
	if n < 10 {
		return string(rune('0' + n))
	}
	return string(rune('0'+n/10)) + string(rune('0'+n%10))
}

// A reason the gate emits but the registry does not name reaches a person as a
// slug, which is the one thing rule 10 forbids. This walks every one of them.
func TestEveryClaimTheGateMakesIsInTheRegistry(t *testing.T) {
	for slug := range claimSlugs() {
		if got := strings.ToLower(reasons.Condition(slug)); got == slug {
			t.Errorf("%s has no registry entry, so a reader would see the slug", slug)
		}
		if got := reasons.Title(slug); got == slug {
			t.Errorf("%s has no title, so a reader would see the slug", slug)
		}
		if got := reasons.Remedy(slug); got == slug {
			t.Errorf("%s has no remedy, so a reader told no is not told how to say yes", slug)
		}
		if got := reasons.Falsifier(slug); got == slug {
			t.Errorf("%s has no falsifier, so nothing would change the verdict", slug)
		}
	}
}
