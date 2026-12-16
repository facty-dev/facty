// Package propose is the second role a model has in facty: it offers something
// the engine will accept or reject.
//
// Sensing reads evidence into facts; proposing offers a *claim about what to
// try*, and nothing here acts on one. The caller validates it against the model
// that will hold it and keeps it only if that model accepts it.
//
// It shares the one model client with the sensing half on purpose: a proposal is
// pinned to disk by prompt, so the same question about the same tree replays
// byte for byte and costs nothing the second time.
package propose

import (
	"encoding/json"
	"fmt"
	"sort"
	"strings"
)

// Proposal is what is being asked for, and what the answer looks like.
type Proposal struct {
	// Ask is one sentence: what the model is being asked to propose.
	Ask string
	// Shape is an example answer. Its keys are the contract, and every one must
	// come back in the reply.
	Shape any
	// Input is the evidence it answers from: the node, the tree, the ontology.
	Input any
}

// Answer is what asks the model: a prompt in, an answer and whether it was
// pinned out. It is a function so the question and its judgement can be proved
// with no provider anywhere near them.
type Answer func(prompt string) (string, bool)

// Prompt states the task, the contract and the evidence, in that order, and
// asks for nothing else: a proposal that carries commentary is a proposal the
// caller has to parse around.
func Prompt(proposal Proposal) string {
	shape := pretty(proposal.Shape)
	input := pretty(proposal.Input)
	return "You propose work for a product's intent tree: the goal, the problems in " +
		"the way, the bets that answer them and the slices that test those bets.\n\n" +
		"What to propose: " + proposal.Ask + "\n\n" +
		"Answer with one JSON object and nothing else. Every key in this example " +
		"must be present, with the same types; values are yours:\n\n" +
		shape + "\n\n" +
		"What you have:\n\n" + input + "\n"
}

// RepairPrompt is the same question with the reason the first answer was
// refused. The reason names a path, so the repair states what the contract
// wanted without restating the whole example: a model that lost a key does not
// need the evidence again, and repeating it makes the cached prompt bigger than
// the question.
func RepairPrompt(prompt, reason string) string {
	return prompt + "\n\nYour previous answer to this question was refused: " + reason +
		"\n\nAnswer again with one JSON object and nothing else, with every key the " +
		"example has.\n"
}

// Ask asks for a proposal and checks it against its own shape.
//
// One repair is allowed. A refusal names the key that was missing, which is
// exactly the instruction the next attempt needs, and a repair is a cheaper
// answer than a caller working around a shape it did not get. It is a second
// question, pinned under its own prompt, not a loop: after it, the answer is
// refused and the caller learns why. Nothing here decides whether an answer is
// good — the tree does that.
func Ask(answer Answer, proposal Proposal) (map[string]any, error) {
	prompt := Prompt(proposal)
	first, pinned := answer(prompt)
	if !pinned {
		return nil, fmt.Errorf("the proposal was not answered: a miss without a live call is " +
			"unproven, never a guess")
	}
	parsed, reason := Parse(first, proposal.Shape)
	if reason == "" {
		return parsed, nil
	}
	second, pinned := answer(RepairPrompt(prompt, reason))
	if !pinned {
		return nil, fmt.Errorf("the repair was not answered: %s", reason)
	}
	parsed, reason = Parse(second, proposal.Shape)
	if reason != "" {
		return nil, fmt.Errorf("the proposal was refused twice: %s", reason)
	}
	return parsed, nil
}

// Parse reads the reply: strips a fenced block if the model wrapped one, parses
// it, and checks the contract.
//
// The check is by example rather than by schema because the example is what the
// prompt showed; a key the caller needs cannot go missing without this failing
// and naming it. The reason is a string so a caller can put it back to the
// model as an instruction.
func Parse(text string, shape any) (map[string]any, string) {
	trimmed := stripFence(strings.TrimSpace(text))
	var value any
	if err := json.Unmarshal([]byte(trimmed), &value); err != nil {
		begin := trimmed
		if len(begin) > 80 {
			begin = begin[:80]
		}
		return nil, fmt.Sprintf("the proposal is not JSON (%v); it began %q", err, begin)
	}
	missing := missingKeys(shape, value)
	if len(missing) > 0 {
		return nil, fmt.Sprintf("the proposal is missing %v; the shape was %s", missing, pretty(shape))
	}
	document, ok := value.(map[string]any)
	if !ok {
		return nil, fmt.Sprintf("the proposal is not an object; it began %q", trimmed)
	}
	return document, ""
}

// missingKeys is every path the example has and the reply does not, so the
// error can name the key rather than say "invalid".
func missingKeys(shape, value any) []string {
	var missing []string
	switch want := shape.(type) {
	case map[string]any:
		got, ok := value.(map[string]any)
		if !ok {
			return []string{"(not an object)"}
		}
		keys := make([]string, 0, len(want))
		for key := range want {
			keys = append(keys, key)
		}
		sort.Strings(keys)
		for _, key := range keys {
			gotValue, present := got[key]
			if !present {
				missing = append(missing, key)
				continue
			}
			for _, path := range missingKeys(want[key], gotValue) {
				missing = append(missing, key+"."+path)
			}
		}
	case []any:
		// An array's example describes its items, not how many there are: one
		// item is enough to check, and none is a legitimate answer.
		if len(want) == 0 {
			return nil
		}
		items, ok := value.([]any)
		if !ok {
			return []string{"(not an array)"}
		}
		for index, item := range items {
			for _, path := range missingKeys(want[0], item) {
				missing = append(missing, fmt.Sprintf("%d.%s", index, path))
			}
		}
	}
	return missing
}

// stripFence removes a fenced code block a model wrapped its answer in.
func stripFence(text string) string {
	if !strings.HasPrefix(text, "```") {
		return text
	}
	rest := text[3:]
	if newline := strings.Index(rest, "\n"); newline >= 0 && !strings.Contains(rest[:newline], "{") {
		rest = rest[newline+1:]
	}
	if end := strings.LastIndex(rest, "```"); end >= 0 {
		rest = rest[:end]
	}
	return strings.TrimSpace(rest)
}

// pretty is a document as the prompt shows it: indented, without HTML escaping.
func pretty(document any) string {
	var out strings.Builder
	encoder := json.NewEncoder(&out)
	encoder.SetEscapeHTML(false)
	encoder.SetIndent("", "  ")
	if err := encoder.Encode(document); err != nil {
		return fmt.Sprint(document)
	}
	return strings.TrimRight(out.String(), "\n")
}
