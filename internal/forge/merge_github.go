package forge

import (
	"context"
	"encoding/json"
	"fmt"
	"net/http"
	"strings"
)

// Checks reads the checks that ran on one commit: one page of them, which is
// what a pull request's own commit carries.
func (g *GitHub) Checks(ctx context.Context, repo, sha string) ([]Check, error) {
	owner, name, err := splitRepo(repo)
	if err != nil {
		return nil, err
	}
	if strings.TrimSpace(sha) == "" {
		return nil, fmt.Errorf("which commit? a pull request names one")
	}
	path := fmt.Sprintf("/repos/%s/%s/commits/%s/check-runs?per_page=100", owner, name, sha)
	raw, err := g.do(ctx, http.MethodGet, path, "application/vnd.github+json", nil)
	if err != nil {
		return nil, err
	}
	var answer struct {
		Runs []struct {
			Name       string `json:"name"`
			Status     string `json:"status"`
			Conclusion string `json:"conclusion"`
		} `json:"check_runs"`
	}
	if err := json.Unmarshal(raw, &answer); err != nil {
		return nil, fmt.Errorf("the check runs did not parse: %w", err)
	}
	checks := make([]Check, 0, len(answer.Runs))
	for _, run := range answer.Runs {
		checks = append(checks, Check{Name: run.Name, Status: run.Status, Conclusion: run.Conclusion})
	}
	return checks, nil
}

// Merge merges one pull request. It is here because a person asked for it, and a
// gate that was not told to merge never reaches it: merging cannot be taken back.
func (g *GitHub) Merge(ctx context.Context, repo string, number int) error {
	owner, name, err := splitRepo(repo)
	if err != nil {
		return err
	}
	path := fmt.Sprintf("/repos/%s/%s/pulls/%d/merge", owner, name, number)
	raw, err := g.do(ctx, http.MethodPut, path, "application/vnd.github+json", nil)
	if err != nil {
		return err
	}
	if strings.Contains(string(raw), `"merged": false`) || strings.Contains(string(raw), `"merged":false`) {
		return fmt.Errorf("%s#%d was not merged: %s", repo, number, strings.TrimSpace(string(raw)))
	}
	return nil
}
