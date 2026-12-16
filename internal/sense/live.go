package sense

import (
	"bytes"
	"encoding/json"
	"fmt"
	"io"
	"net/http"
	"os"
	"path/filepath"
	"time"
)

// Unpinned is a prompt nobody has answered and nobody has paid to answer. It
// names the key, because the key is what a caller can pin.
type Unpinned struct{ Key string }

func (e *Unpinned) Error() string {
	return "no pinned answer for key " + e.Key + ", and nothing was fetched"
}

// DefaultEndpoint is where the one client asks.
const DefaultEndpoint = "https://api.mistral.ai/v1"

// LedgerFile is the record of what was spent, beside the cache. A replay writes
// nothing: a hit is not spend.
const LedgerFile = "llm-calls.jsonl"

// Ask is the one way a prompt is answered: from the cache when it is there,
// from the provider only when a caller said live, and never twice for one key.
func (c *Cache) Ask(prompt string, live bool, endpoint, apiKey string) (string, error) {
	key := c.Key(prompt)
	if text, ok := c.Get(prompt); ok {
		return text, nil
	}
	if !live {
		return "", &Unpinned{Key: Digest(key)}
	}
	if apiKey == "" {
		return "", fmt.Errorf("MISTRAL_API_KEY is not set")
	}
	if endpoint == "" {
		endpoint = DefaultEndpoint
	}
	text, tokens, err := c.fetch(endpoint, apiKey, prompt)
	if err != nil {
		return "", err
	}
	if err := c.pin(key, text); err != nil {
		return "", err
	}
	c.ledger(prompt, key, tokens)
	return text, nil
}

// RequestBody is what is sent, so a test can say what the flag is on without a
// network.
func (c *Cache) RequestBody(prompt string, maxTokens int, jsonMode bool) map[string]any {
	body := map[string]any{
		"model":            c.Model,
		"messages":         []map[string]string{{"role": "user", "content": prompt}},
		"temperature":      0.0,
		"max_tokens":       maxTokens,
		"reasoning_effort": "max",
	}
	if jsonMode {
		body["response_format"] = map[string]string{"type": "json_object"}
	}
	return body
}

// fetch retries with a larger budget when reasoning consumes the completion:
// two rounds over the ladder, and a non-empty answer ends it.
func (c *Cache) fetch(endpoint, apiKey, prompt string) (string, int, error) {
	total := 0
	for round := 0; round < 2; round++ {
		for _, maxTokens := range []int{8000, 16000, 32000, 64000} {
			raw, err := json.Marshal(c.RequestBody(prompt, maxTokens, false))
			if err != nil {
				return "", total, err
			}
			request, err := http.NewRequest(http.MethodPost, endpoint+"/chat/completions", bytes.NewReader(raw))
			if err != nil {
				return "", total, err
			}
			request.Header.Set("Authorization", "Bearer "+apiKey)
			request.Header.Set("Content-Type", "application/json")
			response, err := (&http.Client{Timeout: 240 * time.Second}).Do(request)
			if err != nil {
				return "", total, err
			}
			body, err := io.ReadAll(response.Body)
			_ = response.Body.Close()
			if err != nil {
				return "", total, err
			}
			if response.StatusCode >= 300 {
				// The API's own message survives into ours: it says what to fix.
				return "", total, fmt.Errorf("HTTP %d: %s", response.StatusCode, string(body)[:min(len(body), 300)])
			}
			var payload struct {
				Usage struct {
					PromptTokens     int `json:"prompt_tokens"`
					CompletionTokens int `json:"completion_tokens"`
				} `json:"usage"`
				Choices []struct {
					Message struct {
						Content json.RawMessage `json:"content"`
					} `json:"message"`
				} `json:"choices"`
			}
			if err := json.Unmarshal(body, &payload); err != nil {
				return "", total, err
			}
			total += payload.Usage.PromptTokens + payload.Usage.CompletionTokens
			if len(payload.Choices) == 0 {
				continue
			}
			text := contentText(payload.Choices[0].Message.Content)
			if text != "" {
				return text, total, nil
			}
		}
	}
	return "", total, fmt.Errorf("no answer after two rounds of the budget ladder")
}

// contentText reads a completion's content, which the API returns as a string
// or as a list of parts.
func contentText(raw json.RawMessage) string {
	var text string
	if err := json.Unmarshal(raw, &text); err == nil {
		return text
	}
	var parts []struct {
		Text string `json:"text"`
	}
	if err := json.Unmarshal(raw, &parts); err != nil {
		return ""
	}
	out := ""
	for _, part := range parts {
		out += part.Text
	}
	return out
}

// pin writes the answer where a replay will find it.
func (c *Cache) pin(key, text string) error {
	if err := os.MkdirAll(c.Dir, 0o755); err != nil {
		return err
	}
	raw, err := json.Marshal(entry{Key: key, Text: text})
	if err != nil {
		return err
	}
	return os.WriteFile(filepath.Join(c.Dir, Digest(key)+".json"), raw, 0o644)
}

// ledger appends one line per call that reached a provider. A ledger that cannot
// be written is not a reason to fail a call: bookkeeping, not evidence.
func (c *Cache) ledger(prompt, key string, tokens int) {
	line, err := json.Marshal(map[string]any{
		"at":       time.Now().UTC().Format(time.RFC3339Nano),
		"op":       "gate",
		"provider": c.Provider,
		"model":    c.Model,
		"prompt":   Digest(key),
		"tokens":   tokens,
	})
	if err != nil {
		return
	}
	if err := os.MkdirAll(c.Dir, 0o755); err != nil {
		return
	}
	file, err := os.OpenFile(filepath.Join(c.Dir, LedgerFile), os.O_APPEND|os.O_CREATE|os.O_WRONLY, 0o644)
	if err != nil {
		return
	}
	defer func() { _ = file.Close() }()
	// The ledger is bookkeeping, not evidence: a line that cannot be written
	// does not fail the call that spent the tokens.
	_, _ = file.Write(append(line, '\n'))
}
