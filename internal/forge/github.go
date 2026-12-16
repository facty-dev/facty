package forge

import (
	"context"
	"encoding/json"
	"fmt"
	"io"
	"net/http"
	"strconv"
	"strings"
	"time"
)

// defaultBase is GitHub's API root. A test points Base at its own server.
const defaultBase = "https://api.github.com"

// timeout bounds one call: a forge that does not answer is a verdict nobody
// earned, not something to wait on.
const timeout = 30 * time.Second

func (g *GitHub) base() string {
	if strings.TrimSpace(g.Base) == "" {
		return defaultBase
	}
	return strings.TrimRight(g.Base, "/")
}

// do is one authenticated call. Every endpoint here is the same three lines:
// a URL, a method, and a body that is read or ignored.
func (g *GitHub) do(ctx context.Context, method, path, accept string, body io.Reader) ([]byte, error) {
	ctx, cancel := context.WithTimeout(ctx, timeout)
	defer cancel()
	request, err := http.NewRequestWithContext(ctx, method, g.base()+path, body)
	if err != nil {
		return nil, err
	}
	request.Header.Set("Authorization", "Bearer "+g.Token)
	request.Header.Set("Accept", accept)
	request.Header.Set("X-GitHub-Api-Version", "2022-11-28")
	if body != nil {
		request.Header.Set("Content-Type", "application/json")
	}
	response, err := http.DefaultClient.Do(request)
	if err != nil {
		return nil, err
	}
	defer func() { _ = response.Body.Close() }()
	raw, err := io.ReadAll(response.Body)
	if err != nil {
		return nil, err
	}
	if response.StatusCode < 200 || response.StatusCode > 299 {
		return nil, fmt.Errorf("%s %s answered %d: %s", method, path, response.StatusCode,
			strings.TrimSpace(string(raw)))
	}
	return raw, nil
}

// Pull reads one pull request.
func (g *GitHub) Pull(ctx context.Context, repo string, number int) (PullRequest, error) {
	owner, name, err := splitRepo(repo)
	if err != nil {
		return PullRequest{}, err
	}
	path := fmt.Sprintf("/repos/%s/%s/pulls/%d", owner, name, number)
	raw, err := g.do(ctx, http.MethodGet, path, "application/vnd.github+json", nil)
	if err != nil {
		return PullRequest{}, err
	}
	var answer struct {
		Number int    `json:"number"`
		State  string `json:"state"`
		Title  string `json:"title"`
		Body   string `json:"body"`
		Head   struct {
			SHA string `json:"sha"`
		} `json:"head"`
		Base struct {
			Ref string `json:"ref"`
		} `json:"base"`
		MergedAt string `json:"merged_at"`
	}
	if err := json.Unmarshal(raw, &answer); err != nil {
		return PullRequest{}, fmt.Errorf("the pull request did not parse: %w", err)
	}
	return PullRequest{
		Number: answer.Number, State: answer.State, Title: answer.Title, Body: answer.Body,
		HeadSHA: answer.Head.SHA, BaseRef: answer.Base.Ref, MergedAt: answer.MergedAt,
	}, nil
}

// Merged lists the pull requests that shipped, newest first. GitHub's listing
// carries closed-but-unmerged pull requests too, so they are filtered out here:
// a calibration measures conventions against work that actually shipped.
func (g *GitHub) Merged(ctx context.Context, repo string, limit int) ([]PullRequest, error) {
	owner, name, err := splitRepo(repo)
	if err != nil {
		return nil, err
	}
	if limit < 1 {
		limit = 20
	}
	path := fmt.Sprintf("/repos/%s/%s/pulls?state=closed&per_page=%d&sort=updated&direction=desc",
		owner, name, limit)
	raw, err := g.do(ctx, http.MethodGet, path, "application/vnd.github+json", nil)
	if err != nil {
		return nil, err
	}
	var listed []struct {
		Number   int    `json:"number"`
		State    string `json:"state"`
		Title    string `json:"title"`
		Body     string `json:"body"`
		MergedAt string `json:"merged_at"`
		Head     struct {
			SHA string `json:"sha"`
		} `json:"head"`
		Base struct {
			Ref string `json:"ref"`
		} `json:"base"`
	}
	if err := json.Unmarshal(raw, &listed); err != nil {
		return nil, fmt.Errorf("the pull request list did not parse: %w", err)
	}
	var out []PullRequest
	for _, item := range listed {
		if strings.TrimSpace(item.MergedAt) == "" {
			continue
		}
		out = append(out, PullRequest{
			Number: item.Number, State: item.State, Title: item.Title, Body: item.Body,
			HeadSHA: item.Head.SHA, BaseRef: item.Base.Ref, MergedAt: item.MergedAt,
		})
		if len(out) == limit {
			break
		}
	}
	return out, nil
}

// Diff reads the pull request's changes as a patch: GitHub's diff media type is
// the same document `facty gate` is given by hand.
func (g *GitHub) Diff(ctx context.Context, repo string, number int) (string, error) {
	owner, name, err := splitRepo(repo)
	if err != nil {
		return "", err
	}
	path := fmt.Sprintf("/repos/%s/%s/pulls/%d", owner, name, number)
	raw, err := g.do(ctx, http.MethodGet, path, "application/vnd.github.v3.diff", nil)
	if err != nil {
		return "", err
	}
	return string(raw), nil
}

// Comment writes one comment on the pull request's conversation.
func (g *GitHub) Comment(ctx context.Context, repo string, number int, body string) error {
	owner, name, err := splitRepo(repo)
	if err != nil {
		return err
	}
	path := fmt.Sprintf("/repos/%s/%s/issues/%d/comments", owner, name, number)
	payload, err := json.Marshal(map[string]string{"body": body})
	if err != nil {
		return err
	}
	_, err = g.do(ctx, http.MethodPost, path, "application/vnd.github+json", strings.NewReader(string(payload)))
	return err
}

// Label adds one label, keeping the ones already there: the endpoint adds to the
// set rather than replacing it.
func (g *GitHub) Label(ctx context.Context, repo string, number int, name string) error {
	owner, repository, err := splitRepo(repo)
	if err != nil {
		return err
	}
	path := fmt.Sprintf("/repos/%s/%s/issues/%d/labels", owner, repository, number)
	payload, err := json.Marshal(map[string][]string{"labels": {name}})
	if err != nil {
		return err
	}
	_, err = g.do(ctx, http.MethodPost, path, "application/vnd.github+json", strings.NewReader(string(payload)))
	return err
}

// Number is an issue or pull request number as a person types it.
func Number(text string) (int, error) {
	number, err := strconv.Atoi(strings.TrimSpace(text))
	if err != nil || number < 1 {
		return 0, fmt.Errorf("%q is not a pull request number", text)
	}
	return number, nil
}
