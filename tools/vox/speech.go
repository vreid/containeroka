package main

import (
	"encoding/base64"
	"encoding/binary"
	"encoding/json"
	"errors"
	"fmt"
	"os"
	"path/filepath"
	"regexp"
	"strings"
	"time"
)

const (
	ttsModel          = "Qwen/Qwen3-TTS-VoiceDesign"
	jsonIndent        = "  "
	defaultPreset     = "english"
	defaultDelivery   = "neutral"
	audioWAV          = ".wav"
	roleSystem        = "system"
	roleUser          = "user"
	contentTypeText   = "text"
	jsonFenceParts    = 2
	rawErrorLimit     = 500
	maxSlug           = 32
	wavHeaderMin      = 44
	wavByteRateOffset = 28
	wavByteRateEnd    = 32
)

type contentPart struct {
	Type string `json:"type"`
	Text string `json:"text"`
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

type ttsRequest struct {
	Input          string `json:"input"`
	Voice          string `json:"voice"`
	Language       string `json:"language,omitempty"`
	ResponseFormat string `json:"response_format,omitempty"`
}

type ttsResponse struct {
	Audio string `json:"audio"`
}

type plan struct {
	Text     string `json:"text"`
	Preset   string `json:"preset"`
	Delivery string `json:"delivery"`
}

type result struct {
	Request         string  `json:"request"`
	Text            string  `json:"text,omitempty"`
	VoicePreset     string  `json:"voice_preset,omitempty"`
	Delivery        string  `json:"delivery,omitempty"`
	VoiceDesign     string  `json:"voice_design,omitempty"`
	Language        string  `json:"language,omitempty"`
	Model           string  `json:"model,omitempty"`
	Effort          string  `json:"effort,omitempty"`
	TTSModel        string  `json:"tts_model,omitempty"`
	System          string  `json:"system_prompt,omitempty"`
	User            string  `json:"user_prompt,omitempty"`
	AudioPath       string  `json:"audio_path,omitempty"`
	DurationSeconds float64 `json:"duration_seconds,omitempty"`
	TotalTokens     int     `json:"total_tokens,omitempty"`
	DryRun          bool    `json:"dry_run,omitempty"`
}

func execute(opts options) (result, error) {
	cat, err := loadVoiceCatalog()
	if err != nil {
		return result{}, err
	}

	prompts, err := loadPromptSet(opts.promptsDir)
	if err != nil {
		return result{}, err
	}

	systemPrompt := renderSystemPrompt(prompts, cat.Voices, cat.Deliveries)
	userPrompt := renderUserPrompt(prompts, opts.request)

	res := result{
		Request:  opts.request,
		Model:    opts.model,
		Effort:   opts.effort,
		TTSModel: ttsModel,
		System:   systemPrompt,
		User:     userPrompt,
		DryRun:   opts.dryRun,
	}

	if opts.dryRun {
		pl := plan{Text: opts.request, Preset: defaultPreset, Delivery: defaultDelivery}
		applyOverrides(&pl, opts)
		pl = planWithDefaults(pl)

		res, err = fillPlanResult(res, pl, cat)
		if err != nil {
			return result{}, err
		}

		return res, writeSidecar(opts, metadataBaseName(opts), &res)
	}

	chatKey, ttsKey, err := loadKeys()
	if err != nil {
		return result{}, err
	}

	var pl plan
	if opts.noLLM {
		pl = plan{Text: opts.request, Preset: defaultPreset, Delivery: defaultDelivery}
	} else {
		pl, res.TotalTokens, err = writePlan(chatKey, opts, systemPrompt, userPrompt)
		if err != nil {
			return result{}, err
		}
	}

	applyOverrides(&pl, opts)
	pl = planWithDefaults(pl)

	res, err = fillPlanResult(res, pl, cat)
	if err != nil {
		return result{}, err
	}

	audio, err := speak(ttsKey, res.Text, res.VoiceDesign, res.Language)
	if err != nil {
		return result{}, err
	}

	res.DurationSeconds = wavDuration(audio)

	if err := saveAudio(opts, audio, &res); err != nil {
		return result{}, err
	}

	return res, nil
}

func fillPlanResult(res result, pl plan, cat voiceCatalog) (result, error) {
	voice, err := cat.voice(orDefault(pl.Preset, defaultPreset))
	if err != nil {
		return result{}, err
	}

	delivery, err := cat.delivery(orDefault(pl.Delivery, defaultDelivery))
	if err != nil {
		return result{}, err
	}

	res.Text = pl.Text
	res.VoicePreset = voice.ID
	res.Delivery = delivery.ID
	res.VoiceDesign = composeVoiceDesign(voice, delivery)
	res.Language = voice.Language

	return res, nil
}

func applyOverrides(pl *plan, opts options) {
	if opts.preset != "" {
		pl.Preset = opts.preset
	}

	if opts.delivery != "" {
		pl.Delivery = opts.delivery
	}
}

func planWithDefaults(pl plan) plan {
	pl.Text = strings.TrimSpace(pl.Text)
	pl.Preset = orDefault(pl.Preset, defaultPreset)
	pl.Delivery = orDefault(pl.Delivery, defaultDelivery)

	return pl
}

func loadKeys() (string, string, error) {
	chatKey, err := loadNanoGPTKey()
	if err != nil {
		return "", "", err
	}

	ttsKey, err := loadDeepInfraKey()
	if err != nil {
		return "", "", err
	}

	return chatKey, ttsKey, nil
}

func writePlan(chatKey string, opts options, systemPrompt, userPrompt string) (plan, int, error) {
	req := chatRequest{
		Model:           opts.model,
		Temperature:     promptTemperature,
		MaxTokens:       opts.maxTokens,
		ReasoningEffort: opts.effort,
		Messages: []chatMessage{
			{Role: roleSystem, Content: []contentPart{{Type: contentTypeText, Text: systemPrompt}}},
			{Role: roleUser, Content: []contentPart{{Type: contentTypeText, Text: userPrompt}}},
		},
	}

	var resp chatResponse
	if err := postJSON(nanoGPTBase()+"/api/v1/chat/completions", chatKey, req, &resp, promptTimeout, true); err != nil {
		return plan{}, 0, err
	}

	if len(resp.Choices) == 0 {
		return plan{}, 0, errors.New("speech model returned no choices")
	}

	pl, err := parsePlan(resp.Choices[0].Message.Content)
	if err != nil {
		return plan{}, 0, err
	}

	return pl, resp.Usage.TotalTokens, nil
}

var (
	jsonFenceRE = regexp.MustCompile("(?s)```(?:json)?\\s*(\\{.*\\})\\s*```")
	jsonStartRE = regexp.MustCompile(`(?s)\{.*\}`)
)

func parsePlan(raw string) (plan, error) {
	candidate := strings.TrimSpace(raw)
	if m := jsonFenceRE.FindStringSubmatch(candidate); len(m) == jsonFenceParts {
		candidate = m[1]
	}

	if m := jsonStartRE.FindString(candidate); m != "" {
		candidate = m
	}

	var pl plan
	if err := json.Unmarshal([]byte(candidate), &pl); err != nil {
		return plan{}, fmt.Errorf("parse speech plan: %w (raw: %s)", err, truncate(raw, rawErrorLimit))
	}

	pl.Text = strings.TrimSpace(pl.Text)
	if pl.Text == "" {
		return plan{}, errors.New("speech model returned empty text")
	}

	return pl, nil
}

func speak(ttsKey, text, voiceDesign, language string) ([]byte, error) {
	req := ttsRequest{
		Input:          text,
		Voice:          voiceDesign,
		Language:       language,
		ResponseFormat: "wav",
	}

	var resp ttsResponse

	url := deepInfraBase() + "/v1/inference/" + ttsModel
	if err := postJSON(url, ttsKey, req, &resp, ttsTimeout, true); err != nil {
		return nil, err
	}

	if resp.Audio == "" {
		return nil, errors.New("TTS API returned no audio")
	}

	encoded := resp.Audio
	if strings.HasPrefix(encoded, "data:") {
		if comma := strings.Index(encoded, ","); comma >= 0 {
			encoded = encoded[comma+1:]
		}
	}

	raw, err := base64.StdEncoding.DecodeString(encoded)
	if err != nil {
		return nil, fmt.Errorf("decode TTS audio: %w", err)
	}

	return raw, nil
}

// wavDuration returns the duration in seconds of a PCM WAV file, or 0 if the
// header cannot be parsed.
func wavDuration(raw []byte) float64 {
	if len(raw) < wavHeaderMin || string(raw[:4]) != "RIFF" || string(raw[8:12]) != "WAVE" {
		return 0
	}

	byteRate := float64(binary.LittleEndian.Uint32(raw[wavByteRateOffset:wavByteRateEnd]))
	dataSize := float64(len(raw) - wavHeaderMin)

	if byteRate <= 0 {
		return 0
	}

	return dataSize / byteRate
}

func saveAudio(opts options, raw []byte, res *result) error {
	if err := os.MkdirAll(opts.outDir, dirMode); err != nil {
		return fmt.Errorf("create output dir: %w", err)
	}

	base := opts.name
	if base == "" {
		base = defaultBaseName(opts.request)
	}

	outPath := filepath.Join(opts.outDir, base+audioWAV)
	if err := os.WriteFile(outPath, raw, fileMode); err != nil {
		return fmt.Errorf("write audio %s: %w", outPath, err)
	}

	res.AudioPath = outPath

	return writeSidecar(opts, metadataBaseName(opts), res)
}

func writeSidecar(opts options, base string, res *result) error {
	meta := map[string]any{
		"tool":             "vox",
		"request":          res.Request,
		"text":             res.Text,
		"voice_preset":     res.VoicePreset,
		"delivery":         res.Delivery,
		"voice_design":     res.VoiceDesign,
		"language":         res.Language,
		"audio_path":       res.AudioPath,
		"duration_seconds": res.DurationSeconds,
		"tts_model":        res.TTSModel,
		"model":            res.Model,
		"effort":           res.Effort,
		"total_tokens":     res.TotalTokens,
		"dry_run":          res.DryRun,
	}

	return writeMetadataFile(opts.metadataDir, base, meta)
}

func metadataBaseName(opts options) string {
	if opts.name != "" {
		return opts.name
	}

	return defaultBaseName(opts.request)
}

func defaultBaseName(request string) string {
	re := regexp.MustCompile(`[^a-zA-Z0-9]+`)

	slug := strings.ToLower(strings.Trim(re.ReplaceAllString(request, "-"), "-"))
	if slug == "" {
		slug = "voice"
	}

	if len(slug) > maxSlug {
		slug = strings.Trim(slug[:maxSlug], "-")
	}

	return fmt.Sprintf("vox-%s-%s", time.Now().Format("20060102-150405"), slug)
}

func orDefault(v, fallback string) string {
	v = strings.TrimSpace(v)
	if v == "" {
		return fallback
	}

	return v
}
