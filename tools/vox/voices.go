package main

import (
	"embed"
	"encoding/json"
	"errors"
	"fmt"
	"strings"
)

//go:embed assets/voices/manifest.json
var voicesFS embed.FS

// Voice is one locked Neroka voice preset.
type Voice struct {
	ID          string `json:"id"`
	Language    string `json:"language"`
	Description string `json:"description"`
	Core        string `json:"core"`
}

// Delivery is a per-line delivery clause that never changes the voice core.
type Delivery struct {
	ID          string `json:"id"`
	Description string `json:"description"`
	Clause      string `json:"clause,omitempty"`
}

type voiceCatalog struct {
	Voices     []Voice    `json:"voices"`
	Deliveries []Delivery `json:"deliveries"`
}

func loadVoiceCatalog() (voiceCatalog, error) {
	raw, err := voicesFS.ReadFile("assets/voices/manifest.json")
	if err != nil {
		return voiceCatalog{}, fmt.Errorf("read voice manifest: %w", err)
	}

	var cat voiceCatalog
	if err := json.Unmarshal(raw, &cat); err != nil {
		return voiceCatalog{}, fmt.Errorf("parse voice manifest: %w", err)
	}

	if len(cat.Voices) == 0 {
		return voiceCatalog{}, errors.New("voice manifest has no voices")
	}

	if len(cat.Deliveries) == 0 {
		return voiceCatalog{}, errors.New("voice manifest has no deliveries")
	}

	return cat, nil
}

func (c voiceCatalog) voice(id string) (Voice, error) {
	for _, v := range c.Voices {
		if v.ID == id {
			return v, nil
		}
	}

	return Voice{}, fmt.Errorf("unknown voice preset %q (available: %s)", id, joinVoiceIDs(c.Voices))
}

func (c voiceCatalog) delivery(id string) (Delivery, error) {
	for _, d := range c.Deliveries {
		if d.ID == id {
			return d, nil
		}
	}

	return Delivery{}, fmt.Errorf("unknown delivery %q (available: %s)", id, joinDeliveryIDs(c.Deliveries))
}

func joinVoiceIDs(voices []Voice) string {
	ids := make([]string, 0, len(voices))
	for _, v := range voices {
		ids = append(ids, v.ID)
	}

	return strings.Join(ids, ", ")
}

func joinDeliveryIDs(deliveries []Delivery) string {
	ids := make([]string, 0, len(deliveries))
	for _, d := range deliveries {
		ids = append(ids, d.ID)
	}

	return strings.Join(ids, ", ")
}

// composeVoiceDesign builds the TTS voice string from the locked core plus a
// delivery clause. The core never changes per line; delivery only affects pace.
func composeVoiceDesign(voice Voice, delivery Delivery) string {
	core := strings.TrimSpace(voice.Core)

	clause := strings.TrimSpace(delivery.Clause)
	if clause == "" {
		return core
	}

	return core + " " + clause
}
