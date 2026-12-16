package interview

import (
	"bufio"
	"fmt"
	"io"
	"strings"
)

// saying writes to the surface a person reads. A write that fails is a closed
// terminal, and there is nothing the interview can do about it either way.
type saying struct{ out io.Writer }

func (s saying) line(format string, args ...any) {
	_, _ = fmt.Fprintf(s.out, format+"\n", args...)
}

// Guide conducts one interview where a person can type: it asks the chain's
// next question, writes the answer, and asks again — so a refused answer is
// asked again rather than dropped, and an answer that opens a question gets
// that question. An empty line is not an answer.
//
// The tree's answers belong to the operations that validate them, so the guide
// names the command and stops instead of pretending to collect one.
func Guide(kind Kind, root string, in io.Reader, out io.Writer) error {
	reader := bufio.NewReader(in)
	say := saying{out: out}
	for {
		feed, err := NextFeed(kind, root)
		if err != nil {
			return err
		}
		if feed.Stage == "done" {
			say.line("%s", feed.Question)
			return nil
		}
		if kind != Ontology {
			say.line("%s", feed.Question)
			say.line("%s", feed.Why)
			if feed.AnswerWith != nil {
				say.line("Answer it with: %s", feed.AnswerWith.CLI)
			}
			return nil
		}
		_, _ = fmt.Fprintf(out, "%s\n%s\n> ", feed.Question, feed.Why)
		line, readErr := reader.ReadString('\n')
		if answer := strings.TrimSpace(line); answer != "" {
			if _, answerErr := Answer(kind, root, feed.Slot, answer); answerErr != nil {
				say.line("%v", answerErr)
			} else {
				say.line("Recorded `%s`.", feed.Slot)
			}
		}
		if readErr != nil {
			say.line("nothing more was typed; the interview stops where it is.")
			return nil
		}
	}
}
