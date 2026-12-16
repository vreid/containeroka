package main

import (
	"embed"
	"encoding/base64"
	"encoding/json"
	"errors"
	"fmt"
	"path"
	"strings"
)

//go:embed assets/refs
var refsFS embed.FS

// Ref is one embedded reference image described by the manifest.
type Ref struct {
	ID          string   `json:"id"`
	File        string   `json:"file"`
	Description string   `json:"description"`
	Default     bool     `json:"default"`
	Tags        []string `json:"tags,omitempty"`

	mime string `json:"-"`
}

type refManifest struct {
	Refs []Ref `json:"refs"`
}

func loadRefs() ([]Ref, error) {
	data, err := refsFS.ReadFile("assets/refs/manifest.json")
	if err != nil {
		return nil, fmt.Errorf("read embedded manifest: %w", err)
	}

	var manifest refManifest
	if err := json.Unmarshal(data, &manifest); err != nil {
		return nil, fmt.Errorf("parse embedded manifest: %w", err)
	}

	if len(manifest.Refs) == 0 {
		return nil, errors.New("embedded manifest has no refs")
	}

	seen := map[string]bool{}
	for i := range manifest.Refs {
		if err := validateRef(&manifest.Refs[i], seen); err != nil {
			return nil, err
		}
	}

	return manifest.Refs, nil
}

func validateRef(ref *Ref, seen map[string]bool) error {
	ref.ID = strings.TrimSpace(ref.ID)
	if ref.ID == "" {
		return errors.New("manifest ref has empty id")
	}

	if seen[ref.ID] {
		return fmt.Errorf("manifest has duplicate ref id %q", ref.ID)
	}

	seen[ref.ID] = true
	if ref.File == "" || path.Base(ref.File) != ref.File {
		return fmt.Errorf("manifest ref %q has invalid file %q", ref.ID, ref.File)
	}

	if _, err := refsFS.ReadFile(path.Join("assets/refs", ref.File)); err != nil {
		return fmt.Errorf("ref %q file %q missing from embed: %w", ref.ID, ref.File, err)
	}

	mime, ok := mimeForFile(ref.File)
	if !ok {
		return fmt.Errorf("ref %q has unsupported image extension %q", ref.ID, path.Ext(ref.File))
	}

	ref.mime = mime

	return nil
}

func mimeForFile(file string) (string, bool) {
	switch strings.ToLower(path.Ext(file)) {
	case ".jpg", ".jpeg":
		return "image/jpeg", true
	case extPNG:
		return "image/png", true
	case extWEBP:
		return "image/webp", true
	default:
		return "", false
	}
}

func selectRefs(all []Ref, explicit string) ([]Ref, error) {
	byID := map[string]Ref{}
	for _, ref := range all {
		byID[ref.ID] = ref
	}

	if strings.TrimSpace(explicit) == "" {
		return defaultRefs(all)
	}

	var out []Ref

	seen := map[string]bool{}

	for _, part := range strings.Split(explicit, ",") {
		id := strings.TrimSpace(part)
		if id == "" || seen[id] {
			continue
		}

		ref, ok := byID[id]
		if !ok {
			return nil, fmt.Errorf("unknown ref %q (available: %s)", id, refIDs(all))
		}

		seen[id] = true

		out = append(out, ref)
	}

	if len(out) == 0 {
		return nil, errors.New("--ref was empty")
	}

	return out, nil
}

func defaultRefs(all []Ref) ([]Ref, error) {
	var out []Ref

	for _, ref := range all {
		if ref.Default {
			out = append(out, ref)
		}
	}

	if len(out) == 0 {
		return nil, errors.New("no default ref in manifest; pass --ref")
	}

	return out, nil
}

func refIDs(all []Ref) string {
	ids := make([]string, 0, len(all))
	for _, ref := range all {
		ids = append(ids, ref.ID)
	}

	return strings.Join(ids, ", ")
}

func dataURL(ref Ref) (string, error) {
	b, err := refsFS.ReadFile(path.Join("assets/refs", ref.File))
	if err != nil {
		return "", fmt.Errorf("read ref %q: %w", ref.ID, err)
	}

	return "data:" + ref.mime + ";base64," + base64.StdEncoding.EncodeToString(b), nil
}
