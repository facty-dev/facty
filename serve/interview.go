package serve

import (
	"fmt"
	"strings"

	"facty.dev/facty/internal/interview"
	"facty.dev/facty/internal/ops"
	"facty.dev/facty/internal/strategy"
)

// InterviewPage renders the next question of one interview as the engine says
// it is: the same chain `facty interview` asks, so a screen cannot disagree
// with the terminal about what is missing.
//
// The form is only drawn for a slot this page writes. Every other slot shows
// the operation that owns it, because a row a screen invented would bypass the
// validation the tree does on write.
func InterviewPage(kind interview.Kind, root string) (string, error) {
	feed, err := interview.NextFeed(kind, root)
	if err != nil {
		return "", err
	}
	var out strings.Builder
	fmt.Fprintf(&out, "<h1>%s interview</h1>\n", escape(titleOf(kind)))
	if feed.Stage == "done" {
		fmt.Fprintf(&out, "<p>%s</p>\n", escape(feed.Question))
		if len(feed.Slots) > 0 {
			out.WriteString("<p>Stated: ")
			for i, slot := range feed.Slots {
				if i > 0 {
					out.WriteString(", ")
				}
				fmt.Fprintf(&out, "<code>%s</code>", escape(slot))
			}
			out.WriteString(".</p>\n")
		}
		return out.String(), nil
	}
	fmt.Fprintf(&out, "<h2>%s</h2>\n<p>%s</p>\n<p class=\"why\">%s</p>\n",
		escape(feed.Slot), escape(feed.Question), escape(feed.Context))
	if len(feed.Options) > 0 {
		out.WriteString("<ul>\n")
		for _, option := range feed.Options {
			fmt.Fprintf(&out, "<li><strong>%s</strong> — <code>%s</code></li>\n",
				escape(option.Description), escape(option.Label))
		}
		out.WriteString("</ul>\n")
	}
	if writesHere(kind, feed.Slot) {
		fmt.Fprintf(&out,
			"<form method=\"post\" action=\"%s\">\n<input type=\"hidden\" name=\"slot\" value=\"%s\">\n"+
				"<label for=\"value\">%s</label>\n<input id=\"value\" name=\"value\" autofocus>\n"+
				"<button type=\"submit\">Answer</button>\n</form>\n",
			escape(answerPath(kind)), escape(feed.Slot), escape(feed.Question))
	} else if feed.AnswerWith != nil {
		fmt.Fprintf(&out, "<p>This answer is written by <code>%s</code>.</p>\n",
			escape(feed.AnswerWith.CLI))
	}
	return out.String(), nil
}

// AnswerInterview hands one answer to the interview that asked for it.
//
// The ontology's shape slots land in the document. The tree's answers go
// through the operation that owns the edit — the same operation the CLI and the
// admin panel call — and a slot with no such operation here is refused by name
// rather than written by a screen.
func AnswerInterview(kind interview.Kind, root, slot, value string) (string, error) {
	value = strings.TrimSpace(value)
	if value == "" {
		return "", fmt.Errorf("an answer is the point: type one")
	}
	if kind == interview.Ontology {
		return interview.Answer(kind, root, slot, value)
	}
	arguments, err := treeArguments(root, slot, value)
	if err != nil {
		return "", err
	}
	name := operationFor(slot)
	op, ok := ops.Find(name)
	if !ok {
		return "", fmt.Errorf("this build has no operation named %s", name)
	}
	return op.Run(arguments)
}

// treeArguments turns one answer into the arguments of the operation that owns
// the edit. The measure is a fill on the stated outcome: the same statement
// again, which is the only second call `strategy goal-create` accepts.
func treeArguments(root, slot, value string) (map[string]any, error) {
	arguments := map[string]any{"root": root}
	switch slot {
	case "goal.statement":
		arguments["statement"] = value
	case "goal.measure":
		tree, err := strategy.Load(root)
		if err != nil {
			return nil, err
		}
		arguments["statement"] = tree.Goal.Statement
		arguments["measure"] = value
	case "problem":
		arguments["statement"] = value
	default:
		question, ok := slotRow(slot)
		if !ok {
			return nil, fmt.Errorf("`%s` is not a slot this interview asks for", slot)
		}
		if question.CLI == "" {
			return nil, fmt.Errorf("`%s` has no operation that writes it in this build", slot)
		}
		return nil, fmt.Errorf("`%s` is written by `%s`, which asks for more than one value; "+
			"answer it there", slot, question.CLI)
	}
	return arguments, nil
}

// operationFor is the operation that writes one tree slot.
func operationFor(slot string) string {
	switch slot {
	case "goal.statement", "goal.measure":
		return "ost_goal_create"
	case "problem":
		return "ost_opportunity_create"
	}
	return ""
}

// writesHere says whether this screen can write the slot's answer at all: the
// ontology's shape slots all take one value, and of the tree's, three do.
func writesHere(kind interview.Kind, slot string) bool {
	if kind == interview.Ontology {
		return true
	}
	return operationFor(slot) != ""
}

// answerPath is where the screen posts an answer for one kind.
func answerPath(kind interview.Kind) string {
	if kind == interview.Ontology {
		return "/interview/ontology"
	}
	return "/strategy/interview"
}

// titleOf is the kind as the page heading names it.
func titleOf(kind interview.Kind) string {
	if kind == interview.Ontology {
		return "Ontology"
	}
	return "Tree"
}

// activeKey is the rail entry that lights up for one interview.
func activeKey(kind interview.Kind) string {
	if kind == interview.Ontology {
		return "ontology-interview"
	}
	return "tree"
}

// slotRow is the table row for a slot, for the words a refusal needs.
func slotRow(slot string) (interview.Question, bool) {
	for _, question := range interview.Questions(interview.Ost) {
		if question.Slot == slot {
			return question, true
		}
	}
	return interview.Question{}, false
}
