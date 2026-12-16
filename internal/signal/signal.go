// Package signal reads a slice's pass signal: the value it compares against its
// threshold.
//
// An evaluation that costs no model call and replays byte-identically is only
// possible if the source of a measurement is a closed grammar rather than a
// sentence:
//
//	reviews:<verdict>            whether the newest verdict on this slice is that one
//	json:<path>[#/<pointer>]     a value inside a committed JSON artifact
//
// A source that matches neither, a file that is not there, a pointer that lands
// on nothing — each reads as no value rather than as zero. The difference
// matters: an unreadable signal is `inconclusive`, and reporting it as `missed`
// would blame a person for a missing file.
package signal

import (
	"encoding/json"
	"fmt"
	"os"
	"path/filepath"
	"sort"
	"strconv"
	"strings"
)

// Reading is what a source produced, and what to tell a person about it.
type Reading struct {
	// Measured is the value, verbatim, when one could be read.
	Measured string
	// Found says whether a value was read at all. A reading with no value is
	// inconclusive, never zero.
	Found bool
	// Detail is one line a person reads: where it looked, and what it found or
	// why not.
	Detail string
}

// Read reads one source against a checkout.
func Read(root, experiment, source string) Reading {
	source = strings.TrimSpace(source)
	if verdict, ok := strings.CutPrefix(source, "reviews:"); ok {
		return newestVerdict(root, experiment, strings.TrimSpace(verdict))
	}
	if rest, ok := strings.CutPrefix(source, "json:"); ok {
		return readJSON(root, strings.TrimSpace(rest))
	}
	return nothing(fmt.Sprintf(
		"%q is not a source this can read; use `reviews:<verdict>` or `json:<path>`", source))
}

// nothing is a reading with no value: the signal is unreadable, not zero.
func nothing(detail string) Reading { return Reading{Detail: detail} }

func found(value, detail string) Reading {
	return Reading{Measured: value, Found: true, Detail: detail}
}

// ReviewRecord is one decision a pull request reached, as the signal reads it.
type ReviewRecord struct {
	Repo       string `json:"repo"`
	Number     int    `json:"number"`
	Experiment string `json:"experiment,omitempty"`
	At         string `json:"at"`
	Verdict    string `json:"verdict"`
}

// ReviewsDir is where review records live, relative to a checkout.
func ReviewsDir(root string) string { return filepath.Join(root, ".facty", "reviews") }

// Records reads every review record in the checkout, in a stable order.
func Records(root string) ([]ReviewRecord, error) {
	entries, err := os.ReadDir(ReviewsDir(root))
	if err != nil {
		if os.IsNotExist(err) {
			return nil, nil
		}
		return nil, err
	}
	var out []ReviewRecord
	for _, entry := range entries {
		if entry.IsDir() || !strings.HasSuffix(entry.Name(), ".json") {
			continue
		}
		raw, err := os.ReadFile(filepath.Join(ReviewsDir(root), entry.Name()))
		if err != nil {
			continue
		}
		var record ReviewRecord
		if err := json.Unmarshal(raw, &record); err != nil {
			continue
		}
		out = append(out, record)
	}
	sort.Slice(out, func(i, j int) bool {
		if out[i].At != out[j].At {
			return out[i].At < out[j].At
		}
		return out[i].Number < out[j].Number
	})
	return out, nil
}

// newestVerdict says whether the newest verdict on this slice is the one asked
// about: 1 when it is, 0 when it is not.
//
// What a pass signal is about is the pull request that lands the work, so it
// reads the latest verdict that names the slice rather than counting every
// blocked record in the checkout: a slice whose earlier attempt was blocked and
// whose landed pull request was ready would otherwise read as missed forever.
func newestVerdict(root, experiment, verdict string) Reading {
	if verdict == "" {
		return nothing("`reviews:` needs a verdict, as in `reviews:blocked`")
	}
	records, err := Records(root)
	if err != nil {
		return nothing("the review records could not be read: " + err.Error())
	}
	var newest *ReviewRecord
	for i := range records {
		if records[i].Experiment != experiment {
			continue
		}
		newest = &records[i]
	}
	if newest == nil {
		return nothing("no verdict has named " + experiment + " yet")
	}
	value := "0"
	if newest.Verdict == verdict {
		value = "1"
	}
	return found(value, fmt.Sprintf("the newest verdict on %s is %s, on %s #%d",
		experiment, newest.Verdict, newest.Repo, newest.Number))
}

// readJSON reads one value out of a committed JSON artifact: a path, and an
// optional RFC 6901 pointer inside it.
func readJSON(root, rest string) Reading {
	relative, pointer, _ := strings.Cut(rest, "#")
	if relative == "" {
		return nothing("`json:` needs a path, as in `json:report.json#/misses`")
	}
	path := filepath.Join(root, relative)
	raw, err := os.ReadFile(path)
	if err != nil {
		return nothing(path + " could not be read: " + err.Error())
	}
	var document any
	if err := json.Unmarshal(raw, &document); err != nil {
		return nothing(path + " is not JSON: " + err.Error())
	}
	value, ok := atPointer(document, pointer)
	if !ok {
		return nothing(fmt.Sprintf("%s has nothing at %q", relative, pointer))
	}
	text, ok := textOf(value)
	if !ok {
		return nothing(fmt.Sprintf("%s at %q is not a single value", relative, pointer))
	}
	return found(text, fmt.Sprintf("%s at %q is %s", relative, pointer, text))
}

// atPointer walks an RFC 6901 pointer: "" is the document itself.
func atPointer(document any, pointer string) (any, bool) {
	if pointer == "" || pointer == "/" {
		if pointer == "" {
			return document, true
		}
	}
	if !strings.HasPrefix(pointer, "/") {
		return nil, false
	}
	current := document
	for _, segment := range strings.Split(strings.TrimPrefix(pointer, "/"), "/") {
		segment = strings.ReplaceAll(strings.ReplaceAll(segment, "~1", "/"), "~0", "~")
		switch typed := current.(type) {
		case map[string]any:
			value, ok := typed[segment]
			if !ok {
				return nil, false
			}
			current = value
		case []any:
			index, err := strconv.Atoi(segment)
			if err != nil || index < 0 || index >= len(typed) {
				return nil, false
			}
			current = typed[index]
		default:
			return nil, false
		}
	}
	return current, true
}

// textOf is a JSON value as the one string a threshold is compared against. A
// list or an object is not a measurement, so it reads as no value.
func textOf(value any) (string, bool) {
	switch typed := value.(type) {
	case string:
		return typed, true
	case float64:
		return strconv.FormatFloat(typed, 'f', -1, 64), true
	case bool:
		return strconv.FormatBool(typed), true
	case nil:
		return "", true
	}
	return "", false
}
