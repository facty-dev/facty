// Package serve is the dashboard: server-rendered pages that read artifacts
// through the same types the gate judges with.
//
// A page never calls a model. Everything it shows was decided already, and the
// judgement it renders is the judgement the gate reached — the dashboard asks,
// and does not decide.
package serve

import (
	"encoding/json"
	"fmt"
	"net/http"
	"os"
	"path/filepath"
	"sort"
	"strings"

	laravel "go.laravel.com"
	"go.laravel.com/config"
	"go.laravel.com/db"
	"go.laravel.com/db/sqlite"
	"go.laravel.com/routing"
	"go.laravel.com/web"

	"halogenhq.dev/halogen/console"
	"halogenhq.dev/halogen/react"

	"facty.dev/facty/serve/admin"
	"facty.dev/facty/serve/migrations"
	"facty.dev/facty/serve/models"
	"facty.dev/facty/serve/seeders"

	"facty.dev/facty/internal/gate"
	"facty.dev/facty/internal/interview"
	"facty.dev/facty/internal/judgment"
	"facty.dev/facty/internal/ontology"
	"facty.dev/facty/internal/pack"
	"facty.dev/facty/internal/questions"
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

// ReviewPage renders one judgement as a page: the same ten sections the CLI
// prints, in the order a judgment reads. A page that composed its own summary
// would disagree with the document, so it renders the document.
func ReviewPage(name string, decision *judgment.Decision) string {
	var out strings.Builder
	fmt.Fprintf(&out, "<h1>%s</h1>\n<p>Verdict: <strong>%s</strong></p>\n", escape(name), escape(decision.Verdict))
	for nth, section := range decision.Sections() {
		fmt.Fprintf(&out, "<section><h2>%d %s</h2>\n<p>%s</p>\n", nth+1, escape(section.Heading), escape(section.Question))
		if len(section.Lines) == 0 {
			fmt.Fprintf(&out, "<p>%s</p>\n", escape(section.Empty))
		} else {
			out.WriteString("<ul>\n")
			for _, line := range section.Lines {
				fmt.Fprintf(&out, "<li class=\"%s\">%s</li>\n", escape(string(line.Tone)), escape(line.Text))
			}
			out.WriteString("</ul>\n")
		}
		out.WriteString("</section>\n")
	}
	return out.String()
}

// Review judges one case and renders it, or reports that there is no such case.
func Review(root, name string) (string, bool) {
	onto, err := ontology.Load(filepath.Join(root, ".facty/ontologies/facty-dev-facty.corpus.json"))
	if err != nil {
		return "", false
	}
	caseDir := filepath.Join(root, "tests/gate-corpus", name)
	if _, err := os.Stat(filepath.Join(caseDir, "evidence", "diff.patch")); err != nil {
		return "", false
	}
	cache := &sense.Cache{
		Dir: filepath.Join(root, "tests/gate-corpus/.cache-rs"), Backend: "pydantic",
	}
	decision, err := gate.Decide(caseDir, onto, judgment.DefaultPolicy(), cache)
	if err != nil {
		return "", false
	}
	return ReviewPage(name, decision), true
}

// OntologyPage shows the document the gate judges with. It renders the document
// itself and its own list of what it is missing, so the page cannot disagree
// with the gate about what a convention means.
func OntologyPage(o *ontology.Ontology) string {
	var out strings.Builder
	out.WriteString("<h1>Ontology</h1>\n")
	fmt.Fprintf(&out, "<p>Repository: <strong>%s</strong></p>\n", escape(o.Repo))
	out.WriteString("<table>\n")
	for _, row := range [][2]string{
		{"source", o.Source.PathPattern + " — " + o.Source.Language},
		{"tests", o.Tests.PathPattern + " — " + o.Tests.Framework},
		{"assertion spelling", strings.Join(o.Tests.AssertionTokens, " ")},
		{"config", strings.Join(o.Config.PathPatterns, " ")},
		{"other", strings.Join(o.Other, " ")},
	} {
		fmt.Fprintf(&out, "<tr><th>%s</th><td>%s</td></tr>\n", escape(row[0]), escape(row[1]))
	}
	out.WriteString("</table>\n")
	problems := o.Problems()
	if len(problems) == 0 {
		out.WriteString("<p>No problems: the document says what it knows, and nothing it says contradicts itself.</p>\n")
		return out.String()
	}
	out.WriteString("<h2>What this document is missing</h2>\n<ul>\n")
	for _, issue := range problems {
		fmt.Fprintf(&out, "<li><code>%s</code> %s</li>\n", escape(issue.Field), escape(issue.Detail))
	}
	out.WriteString("</ul>\n")
	return out.String()
}

// OntologyAt reads the checkout's own ontology, or reports that there is none.
func OntologyAt(root string) (*ontology.Ontology, bool) {
	o, err := ontology.Load(filepath.Join(root, ".facty/ontology.json"))
	if err != nil {
		return nil, false
	}
	return o, true
}

// PackRow is one signed pack as the catalog shows it. A pack that fails
// verification is reported as unverified with the reason it failed: showing it
// as signed would be a claim the engine cannot back.
type PackRow struct {
	ID       string
	Version  string
	Kind     string
	Evidence int
	Fixtures int
	Verified bool
	Reason   string
}

// Packs reads every pack on disk, in name order so the page does not
// reshuffle between requests.
func Packs(root string) []PackRow {
	dir := filepath.Join(root, "packs")
	entries, err := os.ReadDir(dir)
	if err != nil {
		return nil
	}
	var rows []PackRow
	for _, entry := range entries {
		path := filepath.Join(dir, entry.Name())
		raw, err := os.ReadFile(filepath.Join(path, "manifest.json"))
		if err != nil {
			continue
		}
		var manifest struct {
			ID      string `json:"id"`
			Version string `json:"version"`
			Kind    string `json:"kind"`
		}
		if err := json.Unmarshal(raw, &manifest); err != nil {
			continue
		}
		row := PackRow{
			ID: manifest.ID, Version: manifest.Version, Kind: manifest.Kind,
			Evidence: countFiles(filepath.Join(path, "evidence")),
			Fixtures: countFiles(filepath.Join(path, "fixtures")),
		}
		if err := pack.Verify(path); err != nil {
			row.Verified = false
			row.Reason = err.Error()
		} else {
			row.Verified = true
		}
		rows = append(rows, row)
	}
	sort.Slice(rows, func(i, j int) bool { return rows[i].ID < rows[j].ID })
	return rows
}

func countFiles(dir string) int {
	entries, err := os.ReadDir(dir)
	if err != nil {
		return 0
	}
	count := 0
	for _, entry := range entries {
		if !entry.IsDir() {
			count++
		}
	}
	return count
}

// PacksPage renders the catalog.
func PacksPage(rows []PackRow) string {
	var out strings.Builder
	out.WriteString("<h1>Packs</h1>\n")
	if len(rows) == 0 {
		out.WriteString("<p>No signed pack is on disk in this checkout.</p>\n")
		return out.String()
	}
	out.WriteString("<table>\n<tr><th>id</th><th>version</th><th>kind</th><th>evidence</th><th>fixtures</th><th>verified</th></tr>\n")
	for _, row := range rows {
		verified := "yes"
		if !row.Verified {
			verified = "no — " + row.Reason
		}
		fmt.Fprintf(&out, "<tr><td>%s</td><td>%s</td><td>%s</td><td>%d</td><td>%d</td><td>%s</td></tr>\n",
			escape(row.ID), escape(row.Version), escape(row.Kind), row.Evidence, row.Fixtures, escape(verified))
	}
	out.WriteString("</table>\n")
	return out.String()
}

// PolicyRow is one thing this system is allowed to do here, and who said so.
// Nothing on this page decides anything: every row is read from the artifact
// that decides it, and the row names the artifact.
type PolicyRow struct {
	Layer  string
	Item   string
	Says   string
	Source string
}

// PolicyRows reads the four layers a policy page is asked about.
func PolicyRows(root string, o *ontology.Ontology) []PolicyRow {
	var rows []PolicyRow
	for _, kind := range []string{"hard", "soft", "richness", "note"} {
		says := ontology.DefaultDisposition(kind)
		source := "the documented default"
		if stated, ok := o.Dispositions[kind]; ok {
			// `hard` cannot be moved: a falsified invariant is not a risk appetite.
			if kind != "hard" {
				says = stated
				source = "stated in .facty/ontology.json"
			} else if stated != says {
				source = "stated as " + stated + ", refused: hard cannot be moved"
			}
		}
		rows = append(rows, PolicyRow{Layer: "what a finding obliges", Item: kind, Says: says, Source: source})
	}
	for _, verb := range []struct {
		name, licence, source string
	}{
		{"comment", "a pack may license it", "pack:review-gate"},
		{"add_label", "a pack may license it", "pack:review-gate"},
		{"recommend_merge", "a pack may license it", "pack:review-gate"},
		{"merge", "no pack may license it: a policy that names a person", "constitution or the auto-merge policy"},
	} {
		rows = append(rows, PolicyRow{Layer: "which verbs a pack may license", Item: verb.name, Says: verb.licence, Source: verb.source})
	}
	enabled, licence, by := MergeState(root)
	says := "no file, so no licence: merging is fail-closed"
	source := filepath.Join(".facty", "auto-merge.json") + " is absent"
	if enabled {
		says = "enabled under " + licence + ", by " + by
		source = filepath.Join(".facty", "auto-merge.json")
	}
	rows = append(rows, PolicyRow{Layer: "whether this repository merges", Item: "auto-merge", Says: says, Source: source})
	for _, class := range []struct {
		name, weight, source string
	}{
		{"direct", "may establish, may not eliminate", "a measurement by a named analyser, or a span retrievable in the artifact"},
		{"corroborated", "establishes with more weight", "direct, confirmed by an independent source after deduplication"},
		{"expert", "less weight than direct", "a model's reading, with the span it read"},
		{"custom", "cannot establish on its own", "similarity to settled work products, with recency decay"},
		{"hearsay", "cannot establish; may only prompt a question", "a summary of a source not in the record"},
	} {
		rows = append(rows, PolicyRow{Layer: "what each evidence class may do", Item: class.name, Says: class.weight, Source: class.source})
	}
	return rows
}

// MergeState reads the auto-merge policy artifact. No file is no licence: the
// default is fail-closed.
func MergeState(root string) (enabled bool, licence string, by string) {
	raw, err := os.ReadFile(filepath.Join(root, ".facty", "auto-merge.json"))
	if err != nil {
		return false, "", ""
	}
	var policy struct {
		Enabled bool   `json:"enabled"`
		Licence string `json:"licence"`
		By      string `json:"by"`
	}
	if err := json.Unmarshal(raw, &policy); err != nil {
		return false, "", ""
	}
	return policy.Enabled, policy.Licence, policy.By
}

// PolicyPage renders the policy screen.
func PolicyPage(root string, o *ontology.Ontology) string {
	var out strings.Builder
	out.WriteString("<h1>Policy</h1>\n")
	fmt.Fprintf(&out, "<p>Read from <code>%s</code>. Nothing here decides anything.</p>\n", escape(root))
	out.WriteString("<table>\n<tr><th>layer</th><th>what</th><th>says</th><th>read from</th></tr>\n")
	for _, row := range PolicyRows(root, o) {
		fmt.Fprintf(&out, "<tr><td>%s</td><td>%s</td><td>%s</td><td>%s</td></tr>\n",
			escape(row.Layer), escape(row.Item), escape(row.Says), escape(row.Source))
	}
	out.WriteString("</table>\n")
	return out.String()
}

// static serves one embedded asset.
func static(contentType string, body []byte) web.Handler {
	return web.WrapHandler(http.HandlerFunc(func(w http.ResponseWriter, _ *http.Request) {
		w.Header().Set("Content-Type", contentType)
		w.WriteHeader(http.StatusOK)
		_, _ = w.Write(body) // the status is already sent: there is nowhere to report a short write
	}))
}

// QuestionRow is one question the gate could not answer for itself: what it
// asked and where it stands.
type QuestionRow struct {
	ID     string
	Claim  string
	Text   string
	Status string
}

// Inbox reads the queue, settled questions included: an answer stays on the
// page and stops appearing in the queue a person works through.
func Inbox(root string) []QuestionRow {
	listed := questions.List(root)
	rows := make([]QuestionRow, 0, len(listed))
	for _, question := range listed {
		rows = append(rows, QuestionRow{
			ID: question.ID, Claim: question.Claim, Text: question.Sentence(), Status: string(question.Status),
		})
	}
	return rows
}

// InboxPage renders the queue. Nothing waiting is a sentence, never a blank.
func InboxPage(rows []QuestionRow) string {
	var out strings.Builder
	out.WriteString("<h1>Inbox</h1>\n<p>What the gate could not read, and put to a person.</p>\n")
	if len(rows) == 0 {
		out.WriteString("<p>Nothing is waiting: no question has been raised that needs a person.</p>\n")
		return out.String()
	}
	out.WriteString("<table>\n<tr><th>id</th><th>claim</th><th>status</th><th>what it asks</th></tr>\n")
	for _, row := range rows {
		fmt.Fprintf(&out, "<tr><td>%s</td><td>%s</td><td>%s</td><td>%s</td></tr>\n",
			escape(row.ID), escape(row.Claim), escape(row.Status), escape(row.Text))
	}
	out.WriteString("</table>\n")
	return out.String()
}

// Options is the application: the SQLite database the admin panel reads, the
// panel itself with the renderer that draws it, and the read-only screens.
//
// Halogen is the dashboard's admin panel. Its resources bind to the models in
// serve/models, which are the relational projection of strategy/tree.json.
func Options(root string) laravel.Options {
	panel := admin.Panel()
	return laravel.Options{
		Drivers:    []db.Driver{sqlite.Driver},
		Migrations: migrations.All,
		Seeders:    seeders.All,
		Packages:   []laravel.Package{react.New(), panel},
		Commands:   console.Commands[models.User](panel),
		Routes: laravel.Routes{
			Bare: func(route *routing.Router, _ *config.Config) {
				route.Get("/app.css", static("text/css; charset=utf-8", stylesheet))
				route.Get("/favicon.ico", static("image/x-icon", favicon))
				route.Get("/", func(_ *web.Request) *web.Response {
					return web.HTML(Shell("Reviews", "reviews", Page(Rows(root))))
				})
				route.Get("/inbox", func(_ *web.Request) *web.Response {
					return web.HTML(Shell("Inbox", "inbox", InboxPage(Inbox(root))))
				})
				route.Get("/strategy/interview", func(_ *web.Request) *web.Response {
					page, err := InterviewPage(interview.Ost, root)
					if err != nil {
						return web.Fail(web.Errorf(http.StatusInternalServerError, "%s", err.Error()))
					}
					return web.HTML(Shell("Tree interview", "tree", page))
				})
				route.Post("/strategy/interview", func(r *web.Request) *web.Response {
					return answer(r, interview.Ost, root)
				})
				route.Get("/interview/ontology", func(_ *web.Request) *web.Response {
					page, err := InterviewPage(interview.Ontology, root)
					if err != nil {
						return web.Fail(web.Errorf(http.StatusInternalServerError, "%s", err.Error()))
					}
					return web.HTML(Shell("Ontology interview", "ontology-interview", page))
				})
				route.Post("/interview/ontology", func(r *web.Request) *web.Response {
					return answer(r, interview.Ontology, root)
				})
				route.Get("/policy", func(_ *web.Request) *web.Response {
					o, ok := OntologyAt(root)
					if !ok {
						o = &ontology.Ontology{}
					}
					return web.HTML(Shell("Policy", "policy", PolicyPage(root, o)))
				})
				route.Get("/packs", func(_ *web.Request) *web.Response {
					return web.HTML(Shell("Packs", "packs", PacksPage(Packs(root))))
				})
				route.Get("/ontology", func(_ *web.Request) *web.Response {
					o, ok := OntologyAt(root)
					if !ok {
						return web.Fail(web.Errorf(http.StatusNotFound, "this checkout has no ontology"))
					}
					return web.HTML(Shell("Ontology", "ontology", OntologyPage(o)))
				})
				route.Get("/reviews/{case}", func(r *web.Request) *web.Response {
					page, ok := Review(root, r.PathValue("case"))
					if !ok {
						return web.Fail(web.Errorf(http.StatusNotFound, "no such case"))
					}
					return web.HTML(Shell("Review", "reviews", page))
				})
			},
			Health: "/up",
		},
	}
}

// Handler is the application as an http.Handler, so a test can drive it without
// a server and a server can mount it without a framework call.
func Handler(root string) (http.Handler, error) {
	return laravel.New(Options(root))
}

// answer reads the form and hands the answer to the interview that asked for
// it. A refusal comes back on the same screen rather than being dropped: the
// question is still the one to answer, and the reason is beside it.
func answer(r *web.Request, kind interview.Kind, root string) *web.Response {
	form, err := r.Bind[answerForm]()
	if err != nil {
		return web.Fail(err)
	}
	if _, err := AnswerInterview(kind, root, form.Slot, form.Value); err != nil {
		page, pageErr := InterviewPage(kind, root)
		if pageErr != nil {
			return web.Fail(web.Errorf(http.StatusInternalServerError, "%s", pageErr.Error()))
		}
		body := fmt.Sprintf("<p class=\"error\">%s</p>\n%s", escape(err.Error()), page)
		return web.HTML(Shell(titleOf(kind)+" interview", activeKey(kind), body))
	}
	return web.Redirect(answerPath(kind))
}

// answerForm is one answer as the screen's form sends it.
type answerForm struct {
	Slot  string `json:"slot"`
	Value string `json:"value"`
}
