package main

import (
	"encoding/json"
	"fmt"
	"os"
	"path/filepath"
	"strings"
)

const (
	metadataDirMode  = 0o700
	metadataFileMode = 0o600
)

// resolveMetadataDir returns the private directory where rich metadata
// (prompts, models, settings, traces) is stored. It defaults outside typical
// agent workspaces: $HOME/.local/state/neroka/metadata/mimic.
func resolveMetadataDir(flagDir string) (string, error) {
	dir := strings.TrimSpace(flagDir)
	if dir == "" {
		dir = strings.TrimSpace(os.Getenv("MIMIC_METADATA_DIR"))
	}

	if dir == "" {
		if root := strings.TrimSpace(os.Getenv("NEROKA_METADATA_DIR")); root != "" {
			dir = filepath.Join(root, "mimic")
		}
	}

	if dir == "" {
		home, err := os.UserHomeDir()
		if err != nil {
			return "", fmt.Errorf("metadata dir: %w", err)
		}

		dir = filepath.Join(home, ".local", "state", "neroka", "metadata", "mimic")
	}

	if err := os.MkdirAll(dir, metadataDirMode); err != nil { //nolint:gosec // private metadata dir chosen by user or default
		return "", fmt.Errorf("create metadata dir %s: %w", dir, err)
	}

	if err := os.Chmod(dir, metadataDirMode); err != nil { //nolint:gosec // private metadata dir is always 0700
		return "", fmt.Errorf("secure metadata dir %s: %w", dir, err)
	}

	return dir, nil
}

func writeMetadataFile(flagDir, base string, meta any) error {
	dir, err := resolveMetadataDir(flagDir)
	if err != nil {
		return err
	}

	b, err := json.MarshalIndent(meta, "", "  ")
	if err != nil {
		return fmt.Errorf("encode metadata: %w", err)
	}

	path := filepath.Join(dir, base+".json")
	if err := os.WriteFile(path, b, metadataFileMode); err != nil {
		return fmt.Errorf("write metadata %s: %w", path, err)
	}

	if err := os.Chmod(path, metadataFileMode); err != nil {
		return fmt.Errorf("secure metadata %s: %w", path, err)
	}

	return nil
}
