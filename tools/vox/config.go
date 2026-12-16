// Package main implements vox, Neroka's uncensored voice generator.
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
	defaultModel      = "yetalabs/kimi-k3.1-pro-abliterated"
	defaultEffort     = "max"
	defaultTokens     = 2048
	defaultTTSModel   = "Qwen/Qwen3-TTS-VoiceDesign"
	tokenMin          = 1
	tokenMax          = 8192
	promptTimeout     = 240 * time.Second
	ttsTimeout        = 300 * time.Second
	nanoGPTBaseURL    = "https://api.nano-gpt.com"
	deepInfraBaseURL  = "https://api.deepinfra.com"
	errBodyLimit      = 2000
	dirMode           = 0o750
	fileMode          = 0o600
	promptTemperature = 0.7
)

func nanoGPTBase() string {
	if v := strings.TrimSpace(os.Getenv("NANO_GPT_BASE_URL")); v != "" {
		return strings.TrimRight(v, "/")
	}

	return nanoGPTBaseURL
}

func deepInfraBase() string {
	if v := strings.TrimSpace(os.Getenv("DEEPINFRA_BASE_URL")); v != "" {
		return strings.TrimRight(v, "/")
	}

	return deepInfraBaseURL
}

func loadNanoGPTKey() (string, error) {
	return loadKey("NANO_GPT_API_KEY", []string{"NANO_GPT_API_KEY", "NANOGPT_API_KEY"})
}

func loadDeepInfraKey() (string, error) {
	return loadKey("DEEPINFRA_API_KEY", []string{"DEEPINFRA_API_KEY"})
}

func loadKey(label string, names []string) (string, error) {
	for _, name := range names {
		if v := strings.TrimSpace(os.Getenv(name)); v != "" {
			return v, nil
		}
	}

	home, err := os.UserHomeDir()
	if err != nil {
		return "", fmt.Errorf("%s not set: %w", label, err)
	}

	return readEnvKey(filepath.Join(home, ".env"), names, label)
}

func readEnvKey(path string, names []string, label string) (string, error) {
	//nolint:gosec // reading the user's own ~/.env is intentional
	f, err := os.Open(path)
	if err != nil {
		return "", fmt.Errorf("%s not set and cannot read %s: %w", label, path, err)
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

	return "", fmt.Errorf("%s not found in environment or %s", label, path)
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

func postJSON(url, apiKey string, payload, out any, timeout time.Duration, bearer bool) error {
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

	if bearer {
		req.Header.Set("Authorization", "Bearer "+apiKey)
	} else {
		req.Header.Set("X-Api-Key", apiKey)
	}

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
