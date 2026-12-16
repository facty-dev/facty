package interview

import (
	"errors"
	"fmt"
	"os"

	"facty.dev/facty/internal/ontology"
	"facty.dev/facty/internal/strategy"
)

// Feed is one question as a surface reads it: the document a harness conducts
// the interview from, and the shape a session's question tool shows.
type Feed struct {
	Type       string      `json:"@type"`
	AnswerWith *AnswerWith `json:"answer_with,omitempty"`
	Answered   []string    `json:"answered,omitempty"`
	Context    string      `json:"context,omitempty"`
	Header     string      `json:"header,omitempty"`
	Kind       string      `json:"kind,omitempty"`
	Options    []Option    `json:"options,omitempty"`
	Problem    *string     `json:"problem,omitempty"`
	Question   string      `json:"question"`
	Slot       string      `json:"slot,omitempty"`
	Slots      []string    `json:"slots,omitempty"`
	Solution   *string     `json:"solution,omitempty"`
	Stage      string      `json:"stage"`
	Why        string      `json:"why,omitempty"`
}

// Option is one thing a person chooses between. A choice is a list of options so
// a question tool can offer them, rather than asking somebody to type an id from
// memory.
type Option struct {
	Label       string `json:"label"`
	Description string `json:"description"`
}

// AnswerWith is the operation that writes an answer, so a harness needs no
// document to conduct an interview.
type AnswerWith struct {
	Operation string `json:"operation"`
	CLI       string `json:"cli"`
}

// NextFeed is the next question of one interview, or the statement that there
// is none left. It is read-only and deterministic: the same artifact and the
// same record give the same bytes.
func NextFeed(kind Kind, root string) (Feed, error) {
	if kind == Ontology {
		return ontologyFeed(root)
	}
	return ostFeed(root)
}

// ostFeed reads the tree and asks its next question.
func ostFeed(root string) (Feed, error) {
	tree, err := loadTree(root)
	if err != nil {
		return Feed{}, err
	}
	answered := KnownOst(tree)
	question, ok := FirstUnanswered(ostQuestions, answered)
	if !ok {
		return Feed{
			Type:     "InterviewQuestion",
			Kind:     string(Ost),
			Stage:    "done",
			Question: "Every slot the tree needs is answered: read it back in strategy/tree.json.",
			Slots:    answered,
		}, nil
	}
	feed := Feed{
		Type:     "InterviewQuestion",
		Kind:     string(Ost),
		Header:   question.Stage,
		Stage:    question.Stage,
		Slot:     question.Slot,
		Question: question.Asks,
		Why:      question.Why,
		Context:  question.Why + " Already answered: " + joinOrNone(answered) + ".",
		Answered: answered,
	}
	if question.Operation != "" {
		feed.AnswerWith = &AnswerWith{Operation: question.Operation, CLI: question.CLI}
	}
	switch question.Slot {
	case "chosen.problem":
		feed.Options = opportunityOptions(tree)
	case "chosen.bet":
		feed.Options = solutionOptions(tree)
	case "bet":
		if len(tree.Opportunities) > 0 {
			id := tree.Opportunities[0].ID
			feed.Problem = &id
		}
	case "slice.statement":
		if len(tree.Solutions) > 0 {
			id := tree.Solutions[len(tree.Solutions)-1].ID
			feed.Solution = &id
		}
	}
	return feed, nil
}

// ontologyFeed reads the document and its record, and asks the next question.
func ontologyFeed(root string) (Feed, error) {
	onto, err := loadOntology(root)
	if err != nil {
		return Feed{}, err
	}
	answers, err := LoadAnswers(root, Ontology)
	if err != nil {
		return Feed{}, err
	}
	answered := KnownOntologyWith(onto, answers)
	question, ok := FirstUnanswered(ontologyQuestions, answered)
	if !ok {
		return Feed{
			Type:     "InterviewQuestion",
			Kind:     string(Ontology),
			Stage:    "done",
			Question: "Every slot this interview asks for is answered.",
			Slots:    answered,
		}, nil
	}
	return Feed{
		Type:     "InterviewQuestion",
		Kind:     string(Ontology),
		Header:   question.Stage,
		Stage:    question.Stage,
		Slot:     question.Slot,
		Question: question.Asks,
		Why:      question.Why,
		Context:  question.Why + " Already answered: " + joinOrNone(answered) + ".",
		Answered: answered,
	}, nil
}

// loadTree reads the intent tree, or an empty one on a checkout that has none:
// the interview is how a checkout gets a tree, so having none is the first turn
// rather than an error.
func loadTree(root string) (*strategy.Tree, error) {
	tree, err := strategy.Load(root)
	if err != nil {
		if errors.Is(err, os.ErrNotExist) {
			return &strategy.Tree{}, nil
		}
		return nil, fmt.Errorf("the intent tree is not readable: %w", err)
	}
	return tree, nil
}

// loadOntology reads the document, or an empty one on a checkout that has not
// adopted: a checkout that never ran adopt can still be asked.
func loadOntology(root string) (*ontology.Ontology, error) {
	path := ontologyPath(root)
	onto, err := ontology.Load(path)
	if err != nil {
		if errors.Is(err, os.ErrNotExist) {
			return &ontology.Ontology{Version: "1"}, nil
		}
		return nil, fmt.Errorf("%s is not an ontology: %w", path, err)
	}
	return onto, nil
}

func opportunityOptions(tree *strategy.Tree) []Option {
	options := make([]Option, 0, len(tree.Opportunities))
	for _, opportunity := range tree.Opportunities {
		options = append(options, Option{Label: opportunity.Statement, Description: opportunity.ID})
	}
	return options
}

func solutionOptions(tree *strategy.Tree) []Option {
	options := make([]Option, 0, len(tree.Solutions))
	for _, solution := range tree.Solutions {
		options = append(options, Option{Label: solution.Statement, Description: solution.ID})
	}
	return options
}

// joinOrNone says what is already answered, in the words a person reads under
// the prompt.
func joinOrNone(slots []string) string {
	if len(slots) == 0 {
		return "nothing yet"
	}
	out := slots[0]
	for _, slot := range slots[1:] {
		out += ", " + slot
	}
	return out
}
