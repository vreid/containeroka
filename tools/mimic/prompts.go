package main

import (
	"embed"
	"fmt"
	"io/fs"
	"os"
	"path"
	"sort"
	"strings"
)

//go:embed assets/prompts
var promptsFS embed.FS

const (
	promptPlaceholderDimensions = "{{DIMENSIONS}}"
	promptPlaceholderRatio      = "{{RATIO}}"
	promptPlaceholderNote       = "{{NOTE}}"
	promptsDirEnv               = "MIMIC_PROMPTS_DIR"
)

type promptFragment struct {
	name string
	body string
}

type promptSet struct {
	system []promptFragment
	user   []promptFragment
}

func loadPromptSet(dir string) (promptSet, error) {
	if dir == "" {
		dir = os.Getenv(promptsDirEnv)
	}

	if dir != "" {
		return loadPromptSetFromFS(os.DirFS(dir), ".")
	}

	return loadPromptSetFromFS(promptsFS, "assets/prompts")
}

func loadPromptSetFromFS(fsys fs.FS, root string) (promptSet, error) {
	system, err := loadPromptDir(fsys, path.Join(root, "system"))
	if err != nil {
		return promptSet{}, err
	}

	user, err := loadPromptDir(fsys, path.Join(root, "user"))
	if err != nil {
		return promptSet{}, err
	}

	if len(system) == 0 {
		return promptSet{}, fmt.Errorf("no system prompts found in %s", path.Join(root, "system"))
	}

	if len(user) == 0 {
		return promptSet{}, fmt.Errorf("no user prompts found in %s", path.Join(root, "user"))
	}

	return promptSet{system: system, user: user}, nil
}

func loadPromptDir(fsys fs.FS, dir string) ([]promptFragment, error) {
	entries, err := fs.ReadDir(fsys, dir)
	if err != nil {
		return nil, fmt.Errorf("read prompt dir %s: %w", dir, err)
	}

	names := make([]string, 0, len(entries))
	for _, entry := range entries {
		if !entry.IsDir() && strings.HasSuffix(entry.Name(), ".md") {
			names = append(names, entry.Name())
		}
	}

	sort.Strings(names)

	parts := make([]promptFragment, 0, len(names))
	for _, name := range names {
		data, err := fs.ReadFile(fsys, path.Join(dir, name))
		if err != nil {
			return nil, fmt.Errorf("read prompt %s/%s: %w", dir, name, err)
		}

		body := strings.TrimSpace(string(data))
		if body != "" {
			parts = append(parts, promptFragment{name: name, body: body})
		}
	}

	return parts, nil
}

func renderFragments(parts []promptFragment, vars map[string]string) string {
	out := make([]string, 0, len(parts))
	for _, part := range parts {
		rendered := part.body
		for key, value := range vars {
			rendered = strings.ReplaceAll(rendered, key, value)
		}

		rendered = strings.TrimSpace(rendered)
		if rendered != "" {
			out = append(out, rendered)
		}
	}

	return strings.Join(out, "\n\n") + "\n"
}

func renderSystemPrompt(set promptSet, refs []Ref) string {
	return renderFragments(set.system, map[string]string{
		"{{REFS}}": describeRefs(refs),
	})
}

func renderUserPrompt(set promptSet, dimensions, ratio, note string) string {
	return renderFragments(set.user, map[string]string{
		promptPlaceholderDimensions: dimensions,
		promptPlaceholderRatio:      ratio,
		promptPlaceholderNote:       note,
	})
}

func describeRefs(refs []Ref) string {
	var b strings.Builder
	for _, ref := range refs {
		fmt.Fprintf(&b, "- id=%s: %s\n", ref.ID, ref.Description)
	}

	return strings.TrimRight(b.String(), "\n")
}
