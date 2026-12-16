package sense

import (
	"encoding/json"
	"errors"
	"net/http"
	"net/http/httptest"
	"os"
	"path/filepath"
	"strings"
	"sync/atomic"
	"testing"
)

func provider(t *testing.T, answer func(n int32) (int, string)) (*httptest.Server, *int32) {
	t.Helper()
	var calls int32
	server := httptest.NewServer(http.HandlerFunc(func(w http.ResponseWriter, r *http.Request) {
		n := atomic.AddInt32(&calls, 1)
		status, body := answer(n)
		w.Header().Set("Content-Type", "application/json")
		w.WriteHeader(status)
		_, _ = w.Write([]byte(body))
	}))
	t.Cleanup(server.Close)
	return server, &calls
}

func completion(content string, tokens int) string {
	raw, _ := json.Marshal(map[string]any{
		"usage": map[string]int{"prompt_tokens": tokens - 5, "completion_tokens": 5},
		"choices": []map[string]any{
			{"message": map[string]any{"content": content}},
		},
	})
	return string(raw)
}

// A prompt nobody pinned and nobody paid for is Unpinned: the refusal names the
// key, and nothing is written.
func TestAMissWithoutLiveIsUnpinned(t *testing.T) {
	dir := t.TempDir()
	cache := &Cache{Dir: dir, Backend: "pydantic", Provider: "host", Model: "m"}
	_, err := cache.Ask("a prompt", false, "", "key")
	var unpinned *Unpinned
	if !errors.As(err, &unpinned) {
		t.Fatalf("a miss without live returned %v, want Unpinned", err)
	}
	if unpinned.Key != Digest(cache.Key("a prompt")) {
		t.Fatalf("the refusal names %s", unpinned.Key)
	}
	entries, _ := os.ReadDir(dir)
	if len(entries) != 0 {
		t.Fatalf("a refusal wrote %d files", len(entries))
	}
}

// With live, the answer is fetched once, pinned where a replay finds it, and
// recorded in the ledger. The second ask costs nothing.
func TestALiveAnswerIsPinnedAndLedgeredOnce(t *testing.T) {
	dir := t.TempDir()
	server, calls := provider(t, func(int32) (int, string) {
		return 200, completion(`{"ok": true}`, 42)
	})
	cache := &Cache{Dir: dir, Backend: "pydantic", Provider: "host", Model: "m"}
	text, err := cache.Ask("a prompt", true, server.URL, "key")
	if err != nil {
		t.Fatalf("ask: %v", err)
	}
	if text != `{"ok": true}` {
		t.Fatalf("answer is %q", text)
	}
	if *calls != 1 {
		t.Fatalf("the provider was called %d times", *calls)
	}
	// A replay: no call, no new ledger line.
	again, err := cache.Ask("a prompt", false, server.URL, "key")
	if err != nil || again != text {
		t.Fatalf("the replay missed: %v %q", err, again)
	}
	if *calls != 1 {
		t.Fatalf("a replay called the provider again: %d calls", *calls)
	}
	ledger, err := os.ReadFile(filepath.Join(dir, LedgerFile))
	if err != nil {
		t.Fatalf("ledger: %v", err)
	}
	lines := strings.Split(strings.TrimSpace(string(ledger)), "\n")
	if len(lines) != 1 {
		t.Fatalf("the ledger has %d lines, want 1", len(lines))
	}
	var line map[string]any
	if err := json.Unmarshal([]byte(lines[0]), &line); err != nil {
		t.Fatalf("ledger line: %v", err)
	}
	if line["tokens"].(float64) != 42 {
		t.Errorf("the ledger records %v tokens, want 42", line["tokens"])
	}
	if line["prompt"] != Digest(cache.Key("a prompt")) {
		t.Errorf("the ledger names %v, want the digest", line["prompt"])
	}
}

// What is sent is the one call the client makes: temperature 0, maximum
// reasoning effort, the ladder's first budget.
func TestTheRequestIsTheOneCall(t *testing.T) {
	dir := t.TempDir()
	var seen map[string]any
	server := httptest.NewServer(http.HandlerFunc(func(w http.ResponseWriter, r *http.Request) {
		if r.URL.Path != "/chat/completions" {
			t.Errorf("the client posted to %s", r.URL.Path)
		}
		if r.Header.Get("Authorization") != "Bearer key" {
			t.Errorf("the authorization header is %q", r.Header.Get("Authorization"))
		}
		_ = json.NewDecoder(r.Body).Decode(&seen)
		_, _ = w.Write([]byte(completion("done", 10)))
	}))
	defer server.Close()
	cache := &Cache{Dir: dir, Backend: "pydantic", Model: "the-model"}
	if _, err := cache.Ask("a prompt", true, server.URL, "key"); err != nil {
		t.Fatalf("ask: %v", err)
	}
	if seen["temperature"].(float64) != 0 {
		t.Errorf("temperature is %v, want 0", seen["temperature"])
	}
	if seen["reasoning_effort"] != "max" {
		t.Errorf("reasoning_effort is %v, want max", seen["reasoning_effort"])
	}
	if seen["max_tokens"].(float64) != 8000 {
		t.Errorf("the first budget is %v, want 8000", seen["max_tokens"])
	}
	if seen["model"] != "the-model" {
		t.Errorf("the model is %v", seen["model"])
	}
}

// An empty completion is not an answer: the ladder spends a larger budget
// before giving up.
func TestAnEmptyCompletionClimbsTheLadder(t *testing.T) {
	dir := t.TempDir()
	server, calls := provider(t, func(n int32) (int, string) {
		if n == 1 {
			return 200, completion("", 10)
		}
		return 200, completion("the answer", 20)
	})
	cache := &Cache{Dir: dir, Backend: "pydantic", Model: "m"}
	text, err := cache.Ask("a prompt", true, server.URL, "key")
	if err != nil || text != "the answer" {
		t.Fatalf("ask: %v %q", err, text)
	}
	if *calls != 2 {
		t.Fatalf("the ladder took %d attempts, want 2", *calls)
	}
}

// The API's own message survives into the error: it says what to fix.
func TestAnErrorStatusCarriesTheAPIsMessage(t *testing.T) {
	dir := t.TempDir()
	server, _ := provider(t, func(int32) (int, string) {
		return 429, `{"message":"rate limited"}`
	})
	cache := &Cache{Dir: dir, Backend: "pydantic", Model: "m"}
	_, err := cache.Ask("a prompt", true, server.URL, "key")
	if err == nil || !strings.Contains(err.Error(), "HTTP 429") || !strings.Contains(err.Error(), "rate limited") {
		t.Fatalf("the refusal is %v", err)
	}
}
