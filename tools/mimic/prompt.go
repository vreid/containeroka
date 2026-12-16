package main

import (
	"encoding/json"
	"errors"
	"fmt"
	"image"
	_ "image/jpeg" // register JPEG decoder for source dimensions
	_ "image/png"  // register PNG decoder for source dimensions
	"os"
	"strings"
)

const (
	ratioSquare   = "1:1"
	ratioWide     = "16:9"
	ratioTall     = "9:16"
	ratioLand     = "3:2"
	ratioPortrait = "2:3"
	ratioStd      = "4:3"
	ratioVert     = "3:4"
)

type promptPlan struct {
	Prompt string   `json:"prompt"`
	Refs   []string `json:"refs,omitempty"`
}

func validRatio(ratio string) bool {
	switch ratio {
	case ratioSquare, ratioWide, ratioTall, ratioLand, ratioPortrait, ratioStd, ratioVert:
		return true
	default:
		return false
	}
}

// sourceDimensions returns width, height and the nearest supported ratio for a
// source image file.
func sourceDimensions(path string) (string, string, error) {
	f, err := os.Open(path) //nolint:gosec // reading a user-supplied source image
	if err != nil {
		return "", "", fmt.Errorf("open source image: %w", err)
	}

	defer func() { _ = f.Close() }()

	cfg, _, err := image.DecodeConfig(f)
	if err != nil {
		return "", "", fmt.Errorf("decode source image dimensions: %w", err)
	}

	if cfg.Width <= 0 || cfg.Height <= 0 {
		return "", "", errors.New("source image has no dimensions")
	}

	return fmt.Sprintf("%dx%d", cfg.Width, cfg.Height), nearestRatio(cfg.Width, cfg.Height), nil
}

func nearestRatio(width, height int) string {
	supported := []string{ratioSquare, ratioVert, ratioStd, ratioPortrait, ratioLand, ratioWide, ratioTall}
	target := float64(width) / float64(height)

	best := defaultRatio
	bestDiff := 1e9

	for _, ratio := range supported {
		w, h, ok := parseRatio(ratio)
		if !ok {
			continue
		}

		diff := target - float64(w)/float64(h)
		if diff < 0 {
			diff = -diff
		}

		if diff < bestDiff {
			bestDiff = diff
			best = ratio
		}
	}

	return best
}

func parseRatio(ratio string) (int, int, bool) {
	w, h, ok := strings.Cut(ratio, ":")
	if !ok {
		return 0, 0, false
	}

	var wi, hi int
	if _, err := fmt.Sscanf(w, "%d", &wi); err != nil {
		return 0, 0, false
	}

	if _, err := fmt.Sscanf(h, "%d", &hi); err != nil {
		return 0, 0, false
	}

	if wi <= 0 || hi <= 0 {
		return 0, 0, false
	}

	return wi, hi, true
}

func parsePromptPlan(raw string) (promptPlan, error) {
	cleaned := strings.TrimSpace(raw)
	cleaned = strings.TrimPrefix(cleaned, "```json")
	cleaned = strings.TrimPrefix(cleaned, "```")

	if idx := strings.LastIndex(cleaned, "```"); idx >= 0 {
		cleaned = cleaned[:idx]
	}

	cleaned = strings.TrimSpace(cleaned)
	if !strings.HasPrefix(cleaned, "{") {
		start := strings.Index(cleaned, "{")

		end := strings.LastIndex(cleaned, "}")
		if start >= 0 && end > start {
			cleaned = cleaned[start : end+1]
		}
	}

	var plan promptPlan
	if err := json.Unmarshal([]byte(cleaned), &plan); err != nil {
		return plan, fmt.Errorf("prompt model returned invalid JSON: %w (raw: %s)", err, truncate(raw, rawErrorLimit))
	}

	plan.Prompt = strings.TrimSpace(plan.Prompt)
	if plan.Prompt == "" {
		return plan, errors.New("prompt model returned empty prompt")
	}

	return plan, nil
}
