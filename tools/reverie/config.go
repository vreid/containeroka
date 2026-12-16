// Package main implements reverie, Neroka's memory dream-weaver.
package main

import (
	"bufio"
	"bytes"
	"context"
	"encoding/json"
	"fmt"
	"io"
	"net/http"
	"os"
	"path/filepath"
	"slices"
	"strings"
	"time"
)

const (
	maxSlug           = 32
	argTraceLimit     = 500
	resultTraceLimit  = 800
	contextClipLimit  = 600
	contextMaxLines   = 4
	contextDefault    = 3
	contextReadMax    = 10
	contextReadLimit  = 1200
	defaultModel      = "yetalabs/kimi-k3.1-pro-abliterated"
	defaultEffort     = "max"
	defaultTokens     = 4096
	tokenMin          = 256
	tokenMax          = 8192
	defaultToolLimit  = 8
	toolLimitMax      = 25
	defaultIterations = 20
	maxIterationsMax  = 20
	callTimeout       = 240 * time.Second
	nanoGPTBaseURL    = "https://api.nano-gpt.com"
	errBodyLimit      = 2000
	promptTemperature = 0.7
	jsonIndent        = "  "
)

func apiBase() string {
	if v := strings.TrimSpace(os.Getenv("NANO_GPT_BASE_URL")); v != "" {
		return strings.TrimRight(v, "/")
	}

	return nanoGPTBaseURL
}

func loadAPIKey() (string, error) {
	names := []string{"NANO_GPT_API_KEY", "NANOGPT_API_KEY"}

	for _, name := range names {
		if v := strings.TrimSpace(os.Getenv(name)); v != "" {
			return v, nil
		}
	}

	home, err := os.UserHomeDir()
	if err != nil {
		return "", fmt.Errorf("NANO_GPT_API_KEY not set: %w", err)
	}

	return readEnvKey(filepath.Join(home, ".env"), names)
}

func readEnvKey(path string, names []string) (string, error) {
	//nolint:gosec // reading the user's own ~/.env is intentional
	f, err := os.Open(path)
	if err != nil {
		return "", fmt.Errorf("NANO_GPT_API_KEY not set and cannot read %s: %w", path, err)
	}

	defer func() { _ = f.Close() }()

	sc := bufio.NewScanner(f)
	for sc.Scan() {
		if key := matchEnvLine(sc.Text(), names); key != "" {
			return key, nil
		}
	}

	if err := sc.Err(); err != nil {
		return "", fmt.Errorf("read %s: %w", path, err)
	}

	return "", fmt.Errorf("NANO_GPT_API_KEY not found in environment or %s", path)
}

func matchEnvLine(line string, names []string) string {
	line = strings.TrimSpace(line)
	if line == "" || strings.HasPrefix(line, "#") {
		return ""
	}

	line = strings.TrimPrefix(line, "export ")

	k, v, ok := strings.Cut(line, "=")
	if !ok {
		return ""
	}

	k = strings.TrimSpace(k)
	if !slices.Contains(names, k) {
		return ""
	}

	v = strings.TrimSpace(v)
	if len(v) >= 2 && (v[0] == '"' && v[len(v)-1] == '"' || v[0] == '\'' && v[len(v)-1] == '\'') {
		v = v[1 : len(v)-1]
	}

	return v
}

func postJSON(url, apiKey string, payload, out any, timeout time.Duration) error {
	body, err := json.Marshal(payload)
	if err != nil {
		return fmt.Errorf("encode request: %w", err)
	}

	ctx, cancel := context.WithTimeout(context.Background(), timeout)
	defer cancel()

	req, err := http.NewRequestWithContext(ctx, http.MethodPost, url, bytes.NewReader(body))
	if err != nil {
		return fmt.Errorf("build request: %w", err)
	}

	req.Header.Set("Content-Type", "application/json")
	req.Header.Set("Authorization", "Bearer "+apiKey)

	resp, err := http.DefaultClient.Do(req)
	if err != nil {
		return fmt.Errorf("request %s: %w", url, err)
	}

	defer func() { _ = resp.Body.Close() }()

	raw, err := io.ReadAll(resp.Body)
	if err != nil {
		return fmt.Errorf("read response: %w", err)
	}

	if resp.StatusCode < 200 || resp.StatusCode >= 300 {
		return fmt.Errorf("HTTP %d from %s: %s", resp.StatusCode, url, truncate(string(raw), errBodyLimit))
	}

	if err := json.Unmarshal(raw, out); err != nil {
		return fmt.Errorf("decode response: %w (body: %s)", err, truncate(string(raw), errBodyLimit))
	}

	return nil
}

func truncate(s string, n int) string {
	if len(s) <= n {
		return s
	}

	return s[:n] + "…"
}
