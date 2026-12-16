package serve

import (
	_ "embed"
	"fmt"
	"strings"
)

// The dashboard's stylesheet and icon travel with the binary: an operator runs
// one file, and nothing is fetched at runtime.
//
//go:embed app.css
var stylesheet []byte

//go:embed favicon.ico
var favicon []byte

// NavEntry is one door in the rail, named by the question its screen answers.
// A reader who has never seen Facty can pick the door without learning our
// words.
type NavEntry struct {
	Key    string
	Href   string
	Label  string
	Answer string
}

// Nav is the console, in the order a person works through it.
var Nav = []NavEntry{
	{"reviews", "/", "Reviews", "what the gate judged"},
	{"inbox", "/inbox", "Inbox", "what the gate could not read"},
	{"tree", "/strategy/interview", "Tree interview", "what is still unstated"},
	{"ontology-interview", "/interview/ontology", "Ontology interview", "what the shape still needs"},
	{"ontology", "/ontology", "Ontology", "what this repository knows"},
	{"policy", "/policy", "Policy", "what it may do, and who allowed it"},
	{"packs", "/packs", "Packs", "the signed packs"},
}

// Shell is the page every screen renders inside: the rail, the skip link, and
// the main column.
func Shell(title, active, body string) string {
	var out strings.Builder
	out.WriteString("<!DOCTYPE html>\n<html lang=\"en\">\n<head>\n<meta charset=\"utf-8\">\n")
	out.WriteString("<meta name=\"viewport\" content=\"width=device-width, initial-scale=1\">\n")
	fmt.Fprintf(&out, "<title>%s — facty</title>\n", escape(title))
	out.WriteString("<link rel=\"stylesheet\" href=\"/app.css\">\n<link rel=\"icon\" href=\"/favicon.ico\">\n</head>\n<body>\n")
	out.WriteString("<a class=\"skip\" href=\"#main\">Skip to content</a>\n<div class=\"shell\">\n")
	out.WriteString("<aside class=\"rail\">\n<a class=\"brand\" href=\"/\">facty<span class=\"dot\">.</span></a>\n")
	out.WriteString("<nav aria-label=\"Sections\">\n")
	for _, entry := range Nav {
		class := "nav-link"
		if entry.Key == active {
			class = "nav-link active"
		}
		fmt.Fprintf(&out, "<a class=\"%s\" href=\"%s\"><span class=\"nav-label\">%s</span>"+
			"<span class=\"nav-ask\">%s</span></a>\n",
			class, escape(entry.Href), escape(entry.Label), escape(entry.Answer))
	}
	out.WriteString("</nav>\n")
	out.WriteString("<p class=\"rail-note\">Evidence in, verdict out. Every screen reads artifacts the " +
		"engine committed; none of them writes one.</p>\n")
	out.WriteString("</aside>\n<main id=\"main\">\n")
	out.WriteString(body)
	out.WriteString("</main>\n</div>\n</body>\n</html>\n")
	return out.String()
}
