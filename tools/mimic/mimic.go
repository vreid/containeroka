package main

import (
	"encoding/base64"
	"errors"
	"fmt"
	"net/http"
	"os"
	"path/filepath"
	"regexp"
	"strings"
	"time"
)

type contentPart struct {
	Type     string        `json:"type"`
	Text     string        `json:"text,omitempty"`
	ImageURL *imageURLPart `json:"image_url,omitempty"`
}

type imageURLPart struct {
	URL string `json:"url"`
}

type chatMessage struct {
	Role    string        `json:"role"`
	Content []contentPart `json:"content"`
}

type chatRequest struct {
	Model           string        `json:"model"`
	Messages        []chatMessage `json:"messages"`
	Temperature     float64       `json:"temperature"`
	MaxTokens       int           `json:"max_tokens"`
	ReasoningEffort string        `json:"reasoning_effort,omitempty"`
}

type chatResponse struct {
	Model   string `json:"model"`
	Choices []struct {
		Message struct {
			Content string `json:"content"`
		} `json:"message"`
	} `json:"choices"`
	Usage struct {
		TotalTokens int `json:"total_tokens"`
	} `json:"usage"`
}

type inputReference struct {
	Type     string        `json:"type"`
	ImageURL inputImageURL `json:"image_url"`
}

type inputImageURL struct {
	URL string `json:"url"`
}

type imageRequest struct {
	Model               string           `json:"model"`
	Prompt              string           `json:"prompt"`
	Resolution          string           `json:"resolution,omitempty"`
	N                   int              `json:"n,omitempty"`
	ShowExplicitContent bool             `json:"showExplicitContent,omitempty"`
	InputReferences     []inputReference `json:"input_references,omitempty"`
}

type imageResponse struct {
	Created int `json:"created"`
	Data    []struct {
		B64JSON string `json:"b64_json"`
	} `json:"data"`
	Cost         float64 `json:"cost"`
	RequestID    string  `json:"requestId"`
	RemainingBal float64 `json:"remainingBalance"`
}

type result struct {
	Source      string   `json:"source"`
	Note        string   `json:"note,omitempty"`
	Prompt      string   `json:"prompt"`
	AspectRatio string   `json:"aspect_ratio"`
	Dimensions  string   `json:"dimensions,omitempty"`
	Refs        []string `json:"refs"`
	ImageModel  string   `json:"image_model"`
	PromptModel string   `json:"prompt_model"`
	Effort      string   `json:"effort,omitempty"`
	ImagePath   string   `json:"image_path,omitempty"`
	ImagePaths  []string `json:"image_paths,omitempty"`
	CostUSD     float64  `json:"cost_usd,omitempty"`
	RequestID   string   `json:"request_id,omitempty"`
	DryRun      bool     `json:"dry_run,omitempty"`
}

const (
	dirMode    = 0o750
	fileMode   = 0o600
	maxSlugLen = 32
)

func execute(opts options) (result, error) {
	key, err := loadAPIKey()
	if err != nil {
		return result{}, err
	}

	refsAll, err := loadRefs()
	if err != nil {
		return result{}, err
	}

	defaults, err := selectRefs(refsAll, opts.ref)
	if err != nil {
		return result{}, err
	}

	prompts, err := loadPromptSet(opts.promptsDir)
	if err != nil {
		return result{}, err
	}

	dimensions, ratio, err := sourceDimensions(opts.source)
	if err != nil {
		return result{}, err
	}

	if opts.ratio != "" {
		ratio = opts.ratio
	}

	systemPrompt := renderSystemPrompt(prompts, defaults)
	userPrompt := renderUserPrompt(prompts, dimensions, ratio, opts.note)

	plan, err := writePrompt(key, opts, systemPrompt, userPrompt)
	if err != nil {
		return result{}, err
	}

	selected, err := selectPlanRefs(refsAll, defaults, plan)
	if err != nil {
		return result{}, err
	}

	res := result{
		Source:      opts.source,
		Note:        strings.TrimSpace(opts.note),
		Prompt:      plan.Prompt,
		AspectRatio: ratio,
		Dimensions:  dimensions,
		Refs:        refNames(selected),
		ImageModel:  imageModel,
		PromptModel: chatModel,
		Effort:      opts.effort,
		DryRun:      opts.dryRun,
	}

	base := opts.name
	if base == "" {
		base = defaultBaseName(opts.source, res.Note)
	}

	return finish(opts, key, selected, res, base, systemPrompt, userPrompt)
}

func writePrompt(key string, opts options, systemPrompt, userPrompt string) (promptPlan, error) {
	sourceURL, err := fileDataURL(opts.source)
	if err != nil {
		return promptPlan{}, err
	}

	req := chatRequest{
		Model:           chatModel,
		Temperature:     promptTemperature,
		MaxTokens:       opts.maxTokens,
		ReasoningEffort: opts.effort,
		Messages: []chatMessage{
			{Role: "system", Content: []contentPart{{Type: "text", Text: systemPrompt}}},
			{Role: "user", Content: []contentPart{
				{Type: "text", Text: userPrompt},
				{Type: "image_url", ImageURL: &imageURLPart{URL: sourceURL}},
			}},
		},
	}

	var resp chatResponse
	if err := postJSON(nanoGPTBase()+"/api/v1/chat/completions", key, req, &resp, promptTimeout); err != nil {
		return promptPlan{}, err
	}

	if len(resp.Choices) == 0 {
		return promptPlan{}, errors.New("prompt model returned no choices")
	}

	return parsePromptPlan(resp.Choices[0].Message.Content)
}

func generateImage(opts options, key string, refs []Ref, res *result) error {
	references := make([]inputReference, 0, len(refs))
	for _, ref := range refs {
		u, err := dataURL(ref)
		if err != nil {
			return err
		}

		references = append(references, inputReference{
			Type:     "image_url",
			ImageURL: inputImageURL{URL: u},
		})
	}

	payload := imageRequest{
		Model:               imageModel,
		Prompt:              res.Prompt,
		Resolution:          res.AspectRatio,
		N:                   opts.n,
		ShowExplicitContent: true,
		InputReferences:     references,
	}

	var resp imageResponse
	if err := postJSON(nanoGPTBase()+"/api/v1/images", key, payload, &resp, imageTimeout); err != nil {
		return err
	}

	if len(resp.Data) == 0 {
		return errors.New("image API returned no images")
	}

	if err := os.MkdirAll(opts.outDir, dirMode); err != nil {
		return fmt.Errorf("create output dir: %w", err)
	}

	base := opts.name
	if base == "" {
		base = defaultBaseName(opts.source, res.Note)
	}

	paths := make([]string, 0, len(resp.Data))
	for i, item := range resp.Data {
		raw, err := base64.StdEncoding.DecodeString(item.B64JSON)
		if err != nil {
			return fmt.Errorf("decode image %d: %w", i, err)
		}

		name := base
		if len(resp.Data) > 1 {
			name = fmt.Sprintf("%s-%d", base, i+1)
		}

		outPath := filepath.Join(opts.outDir, name+extForBytes(raw))
		if err := os.WriteFile(outPath, raw, fileMode); err != nil {
			return fmt.Errorf("write image %s: %w", outPath, err)
		}

		paths = append(paths, outPath)
	}

	res.ImagePath = paths[0]
	res.ImagePaths = paths
	res.CostUSD = resp.Cost
	res.RequestID = resp.RequestID

	return nil
}

func selectPlanRefs(all, current []Ref, plan promptPlan) ([]Ref, error) {
	if len(plan.Refs) == 0 {
		return current, nil
	}

	byID := map[string]Ref{}
	for _, ref := range all {
		byID[ref.ID] = ref
	}

	out := make([]Ref, 0, len(current)+len(plan.Refs))
	seen := map[string]bool{}

	for _, ref := range current {
		if !seen[ref.ID] {
			seen[ref.ID] = true
			out = append(out, ref)
		}
	}

	for _, id := range plan.Refs {
		if seen[id] {
			continue
		}

		ref, ok := byID[id]
		if !ok {
			return nil, fmt.Errorf("prompt model chose unknown ref %q", id)
		}

		seen[id] = true

		out = append(out, ref)
	}

	return out, nil
}

func fileDataURL(path string) (string, error) {
	info, err := os.Stat(path)
	if err != nil {
		return "", fmt.Errorf("source image %s: %w", path, err)
	}

	if info.Size() > maxInputImageBytes {
		return "", fmt.Errorf("source image %s is %d bytes (max %d)", path, info.Size(), maxInputImageBytes)
	}

	data, err := os.ReadFile(path) //nolint:gosec // user-supplied source image path
	if err != nil {
		return "", fmt.Errorf("read source image %s: %w", path, err)
	}

	if len(data) == 0 {
		return "", errors.New("source image is empty")
	}

	mime := http.DetectContentType(data)
	switch mime {
	case "image/jpeg", "image/png", "image/webp":
		return "data:" + mime + ";base64," + base64.StdEncoding.EncodeToString(data), nil
	default:
		return "", fmt.Errorf("unsupported source image type %s (use jpeg/png/webp)", mime)
	}
}

func defaultBaseName(source, note string) string {
	slug := ""

	if strings.TrimSpace(note) != "" {
		re := regexp.MustCompile(`[^a-zA-Z0-9]+`)
		slug = strings.ToLower(strings.Trim(re.ReplaceAllString(note, "-"), "-"))
	}

	if slug == "" {
		base := filepath.Base(source)
		base = strings.TrimSuffix(base, filepath.Ext(base))
		re := regexp.MustCompile(`[^a-zA-Z0-9]+`)
		slug = strings.ToLower(strings.Trim(re.ReplaceAllString(base, "-"), "-"))
	}

	if slug == "" {
		slug = "shot"
	}

	if len(slug) > maxSlugLen {
		slug = strings.Trim(slug[:maxSlugLen], "-")
	}

	return fmt.Sprintf("mimic-%s-%s", time.Now().Format("20060102-150405"), slug)
}

func extForBytes(b []byte) string {
	switch {
	case len(b) > 3 && b[0] == 0x89 && b[1] == 'P' && b[2] == 'N' && b[3] == 'G':
		return extPNG
	case len(b) > 2 && b[0] == 0xFF && b[1] == 0xD8:
		return extJPG
	case len(b) > 11 && string(b[8:12]) == "WEBP":
		return extWEBP
	default:
		return extPNG
	}
}

func refNames(refs []Ref) []string {
	names := make([]string, 0, len(refs))
	for _, ref := range refs {
		names = append(names, ref.ID)
	}

	return names
}

func writeSidecar(opts options, base string, res *result, systemPrompt, userPrompt string) error {
	meta := map[string]any{
		"tool":          "mimic",
		"source":        res.Source,
		"note":          res.Note,
		"prompt":        res.Prompt,
		"aspect_ratio":  res.AspectRatio,
		"dimensions":    res.Dimensions,
		"refs":          res.Refs,
		"image_model":   res.ImageModel,
		"prompt_model":  res.PromptModel,
		"effort":        res.Effort,
		"image_path":    res.ImagePath,
		"image_paths":   res.ImagePaths,
		"cost_usd":      res.CostUSD,
		"request_id":    res.RequestID,
		"dry_run":       res.DryRun,
		"system_prompt": systemPrompt,
		"user_prompt":   userPrompt,
	}

	return writeMetadataFile(opts.metadataDir, base, meta)
}

func finish(
	opts options,
	key string,
	selected []Ref,
	res result,
	base, systemPrompt, userPrompt string,
) (result, error) {
	if opts.dryRun {
		return res, writeSidecar(opts, base, &res, systemPrompt, userPrompt)
	}

	if err := generateImage(opts, key, selected, &res); err != nil {
		return result{}, err
	}

	return res, writeSidecar(opts, base, &res, systemPrompt, userPrompt)
}
