package signal

import (
	"os"
	"path/filepath"
	"strings"
	"testing"
)

// A json source reads one value out of a committed artifact, by pointer.
func TestAJSONSourceReadsOneValue(t *testing.T) {
	root := t.TempDir()
	if err := os.WriteFile(filepath.Join(root, "report.json"),
		[]byte(`{"misses": 3, "nested": {"names": ["a", "b"]}, "ok": true}`), 0o644); err != nil {
		t.Fatal(err)
	}
	reading := Read(root, "EXP-1", "json:report.json#/misses")
	if !reading.Found || reading.Measured != "3" {
		t.Fatalf("reading = %+v", reading)
	}
	if got := Read(root, "EXP-1", "json:report.json#/nested/names/1"); !got.Found || got.Measured != "b" {
		t.Errorf("nested value = %+v", got)
	}
	if got := Read(root, "EXP-1", "json:report.json#/ok"); !got.Found || got.Measured != "true" {
		t.Errorf("boolean value = %+v", got)
	}
}

// An unreadable source is no value rather than zero: an inconclusive signal is
// not a missed slice.
func TestAnUnreadableSourceIsNoValue(t *testing.T) {
	root := t.TempDir()
	if err := os.WriteFile(filepath.Join(root, "report.json"),
		[]byte(`{"misses": [1, 2], "nested": {"names": ["a"]}}`), 0o644); err != nil {
		t.Fatal(err)
	}
	for _, source := range []string{
		"json:absent.json#/misses", "json:report.json#/nothing",
		"json:report.json#/misses", "sentence:whatever", "reviews:",
	} {
		if reading := Read(root, "EXP-1", source); reading.Found {
			t.Errorf("%q found a value: %+v", source, reading)
		}
	}
}

// The newest verdict on the slice is what a reviews source reads: 1 when it is
// the verdict asked about, 0 when it is not. An older blocked verdict must not
// make a landed ready pull request read as missed forever.
func TestTheReviewsSourceReadsTheNewestVerdictOnTheSlice(t *testing.T) {
	root := t.TempDir()
	write := func(name, verdict, at string) {
		dir := ReviewsDir(root)
		if err := os.MkdirAll(dir, 0o755); err != nil {
			t.Fatal(err)
		}
		body := `{"repo":"o/r","number":12,"experiment":"EXP-1","at":"` + at + `","verdict":"` + verdict + `"}`
		if err := os.WriteFile(filepath.Join(dir, name), []byte(body), 0o644); err != nil {
			t.Fatal(err)
		}
	}
	if reading := Read(root, "EXP-1", "reviews:blocked"); reading.Found {
		t.Fatalf("a repository with no review records read a value: %+v", reading)
	}
	write("a.json", "blocked", "2026-11-01T00:00:00Z")
	write("b.json", "ready", "2026-12-01T00:00:00Z")
	if got := Read(root, "EXP-1", "reviews:blocked"); !got.Found || got.Measured != "0" {
		t.Errorf("the newest verdict is ready, so blocked reads 0: %+v", got)
	}
	if got := Read(root, "EXP-1", "reviews:ready"); !got.Found || got.Measured != "1" {
		t.Errorf("the newest verdict is ready: %+v", got)
	}
	if got := Read(root, "EXP-9", "reviews:blocked"); got.Found {
		t.Errorf("a slice no verdict named read a value: %+v", got)
	}
	if !strings.Contains(Read(root, "EXP-1", "reviews:blocked").Detail, "ready") {
		t.Error("the reading does not say what the newest verdict was")
	}
}
