// Package serve is the dashboard: server-rendered pages that read artifacts
// through the same types the gate judges with.
//
// A page never calls a model. Everything it shows was decided already, and the
// judgement it renders is the judgement the gate reached — the dashboard asks,
// and does not decide.
package serve

import (
	"fmt"
	"net/http"
	"os"
	"path/filepath"
	"sort"
	"strings"

	laravel "go.laravel.com"
	"go.laravel.com/config"
	"go.laravel.com/routing"
	"go.laravel.com/web"

	"facty.dev/facty/internal/gate"
	"facty.dev/facty/internal/judgment"
	"facty.dev/facty/internal/ontology"
	"facty.dev/facty/internal/sense"
)

// Row is one case as the review queue shows it.
type Row struct {
	Name    string
	Verdict string
	Reasons []string
}

// Root is where the checkout's artifacts live: FACTY_ROOT, or the working
// directory when nothing says otherwise.
func Root() string {
	if root := os.Getenv("FACTY_ROOT"); root != "" {
		return root
	}
	return "."
}

// Rows judges every corpus case and reports what the gate decided.
func Rows(root string) []Row {
	ontoPath := filepath.Join(root, ".facty/ontologies/facty-dev-facty.corpus.json")
	onto, err := ontology.Load(ontoPath)
	if err != nil {
		return nil
	}
	cache := &sense.Cache{
		Dir: filepath.Join(root, "tests/gate-corpus/.cache-rs"), Backend: "pydantic",
	}
	dir := filepath.Join(root, "tests/gate-corpus")
	entries, err := os.ReadDir(dir)
	if err != nil {
		return nil
	}
	var rows []Row
	for _, entry := range entries {
		if !entry.IsDir() {
			continue
		}
		caseDir := filepath.Join(dir, entry.Name())
		if _, err := os.Stat(filepath.Join(caseDir, "evidence", "diff.patch")); err != nil {
			continue
		}
		decision, err := gate.Decide(caseDir, onto, judgment.DefaultPolicy(), cache)
		if err != nil {
			continue
		}
		rows = append(rows, Row{Name: entry.Name(), Verdict: decision.Verdict, Reasons: decision.Reasons})
	}
	sort.Slice(rows, func(i, j int) bool { return rows[i].Name < rows[j].Name })
	return rows
}

// Page renders the queue.
func Page(rows []Row) string {
	var out strings.Builder
	out.WriteString("<!doctype html>\n<meta charset=\"utf-8\">\n<title>facty — reviews</title>\n")
	out.WriteString("<h1>Reviews</h1>\n<p>The verdict each case reached, as the gate decided it.</p>\n")
	if len(rows) == 0 {
		out.WriteString("<p>No case could be judged: the corpus or the ontology is missing.</p>\n")
		return out.String()
	}
	out.WriteString("<table>\n<tr><th>case</th><th>verdict</th><th>what did not hold</th></tr>\n")
	for _, row := range rows {
		fmt.Fprintf(&out, "<tr><td>%s</td><td>%s</td><td>%s</td></tr>\n",
			escape(row.Name), escape(row.Verdict), escape(strings.Join(row.Reasons, ", ")))
	}
	out.WriteString("</table>\n")
	return out.String()
}

func escape(text string) string {
	return strings.NewReplacer("&", "&amp;", "<", "&lt;", ">", "&gt;").Replace(text)
}

// Handler is the application as an http.Handler, so a test can drive it without
// a server and a server can mount it without a framework call.
func Handler(root string) (http.Handler, error) {
	app, err := laravel.New(laravel.Options{
		Routes: laravel.Routes{
			Bare: func(route *routing.Router, cfg *config.Config) {
				route.Get("/", func(r *web.Request) *web.Response {
					return web.HTML(Page(Rows(root)))
				})
			},
			Health: "/up",
		},
	})
	return app, err
}
