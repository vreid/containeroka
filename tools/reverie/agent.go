package main

import (
	"encoding/json"
	"errors"
	"fmt"
	"regexp"
	"strings"
	"time"
)

const (
	jsonTypeFunction   = "function"
	jsonTypeObject     = "object"
	jsonTypeString     = "string"
	jsonTypeBoolean    = "boolean"
	jsonTypeInteger    = "integer"
	jsonKeyProperties  = "properties"
	jsonKeyDescription = "description"
	jsonKeyChannel     = "channel"
	jsonKeyType        = "type"
)

type toolFunction struct {
	Name        string         `json:"name"`
	Description string         `json:"description"`
	Parameters  map[string]any `json:"parameters"`
}

type toolDef struct {
	Type     string       `json:"type"`
	Function toolFunction `json:"function"`
}

type toolCall struct {
	ID       string `json:"id"`
	Type     string `json:"type"`
	Function struct {
		Name      string `json:"name"`
		Arguments string `json:"arguments"`
	} `json:"function"`
}

type chatMessage struct {
	Role       string     `json:"role"`
	Content    any        `json:"content"`
	ToolCalls  []toolCall `json:"tool_calls,omitempty"`
	ToolCallID string     `json:"tool_call_id,omitempty"`
}

type chatRequest struct {
	Model           string        `json:"model"`
	Messages        []chatMessage `json:"messages"`
	Tools           []toolDef     `json:"tools,omitempty"`
	ToolChoice      string        `json:"tool_choice,omitempty"`
	Temperature     float64       `json:"temperature"`
	MaxTokens       int           `json:"max_tokens"`
	ReasoningEffort string        `json:"reasoning_effort,omitempty"`
}

type chatResponse struct {
	Model   string `json:"model"`
	Choices []struct {
		FinishReason string `json:"finish_reason"`
		Message      struct {
			Content   any        `json:"content"`
			ToolCalls []toolCall `json:"tool_calls"`
		} `json:"message"`
	} `json:"choices"`
	Usage struct {
		PromptTokens     int `json:"prompt_tokens"`
		CompletionTokens int `json:"completion_tokens"`
		TotalTokens      int `json:"total_tokens"`
	} `json:"usage"`
}

type toolTrace struct {
	Iteration int    `json:"iteration"`
	Tool      string `json:"tool"`
	Arguments string `json:"arguments,omitempty"`
	Result    string `json:"result,omitempty"`
	Error     string `json:"error,omitempty"`
}

type result struct {
	Request       string      `json:"request"`
	Memory        string      `json:"memory,omitempty"`
	Model         string      `json:"model,omitempty"`
	Effort        string      `json:"effort,omitempty"`
	System        string      `json:"system_prompt,omitempty"`
	User          string      `json:"user_prompt,omitempty"`
	Iterations    int         `json:"iterations,omitempty"`
	MaxIterations int         `json:"max_iterations,omitempty"`
	Trace         []toolTrace `json:"trace,omitempty"`
	TotalTokens   int         `json:"total_tokens,omitempty"`
	DryRun        bool        `json:"dry_run,omitempty"`
}

func execute(opts options) (result, error) {
	prompts, err := loadPromptSet(opts.promptsDir)
	if err != nil {
		return result{}, err
	}

	systemPrompt := renderSystemPrompt(prompts, opts.maxIterations)
	userPrompt := renderUserPrompt(prompts, opts.request)

	res := result{
		Request:       opts.request,
		Model:         opts.model,
		Effort:        opts.effort,
		System:        systemPrompt,
		User:          userPrompt,
		MaxIterations: opts.maxIterations,
		DryRun:        opts.dryRun,
	}

	if opts.dryRun {
		res, err = dryRunResult(res)
		if err != nil {
			return result{}, err
		}

		return res, writeMetadata(opts, res)
	}

	key, err := loadAPIKey()
	if err != nil {
		return result{}, err
	}

	res, err = runAgentLoop(opts, key, systemPrompt, userPrompt, res)
	if err != nil {
		return result{}, err
	}

	return res, writeMetadata(opts, res)
}

func writeMetadata(opts options, res result) error {
	meta := map[string]any{
		"tool":           "reverie",
		"request":        res.Request,
		"memory":         res.Memory,
		"model":          res.Model,
		"effort":         res.Effort,
		"system_prompt":  res.System,
		"user_prompt":    res.User,
		"iterations":     res.Iterations,
		"max_iterations": res.MaxIterations,
		"trace":          res.Trace,
		"total_tokens":   res.TotalTokens,
		"dry_run":        res.DryRun,
	}

	return writeMetadataFile(opts.metadataDir, "reverie-"+timeNowSlug(res.Request), meta)
}

var regexpNonAlnum = regexp.MustCompile(`[^a-z0-9]+`)

func timeNowSlug(request string) string {
	slug := strings.Trim(regexpNonAlnum.ReplaceAllString(strings.ToLower(strings.TrimSpace(request)), "-"), "-")
	if slug == "" {
		slug = "memory"
	}

	if len(slug) > maxSlug {
		slug = strings.Trim(slug[:maxSlug], "-")
	}

	return time.Now().Format("20060102-150405") + "-" + slug
}

func dryRunResult(res result) (result, error) {
	chans, msgs, err := archiveStats()
	if err != nil {
		return result{}, err
	}

	res.Iterations = 0
	res.Trace = []toolTrace{{
		Iteration: 0, Tool: "archive_stats",
		Result: fmt.Sprintf("%d channels, %d messages", chans, msgs),
	}}

	return res, nil
}

func runAgentLoop(opts options, key, systemPrompt, userPrompt string, res result) (result, error) {
	messages := []chatMessage{
		{Role: "system", Content: systemPrompt},
		{Role: "user", Content: userPrompt},
	}

	tools := buildToolDefs()

	for iteration := range opts.maxIterations {
		resp, err := callModel(key, opts, messages, tools)
		if err != nil {
			return result{}, err
		}

		res.TotalTokens += resp.Usage.TotalTokens
		res.Iterations = iteration + 1

		msg := resp.Choices[0].Message
		if len(msg.ToolCalls) == 0 {
			res.Memory = strings.TrimSpace(flattenContent(msg.Content))
			if res.Memory == "" {
				return result{}, errors.New("model stopped without writing a memory")
			}

			return res, nil
		}

		messages, res.Trace = handleToolCalls(msg.ToolCalls, iteration+1, messages, res.Trace)
	}

	return result{}, fmt.Errorf("model did not finish within %d tool iterations", opts.maxIterations)
}

func callModel(key string, opts options, messages []chatMessage, tools []toolDef) (chatResponse, error) {
	req := chatRequest{
		Model:           opts.model,
		Messages:        messages,
		Tools:           tools,
		Temperature:     promptTemperature,
		MaxTokens:       opts.maxTokens,
		ReasoningEffort: opts.effort,
	}

	var resp chatResponse
	if err := postJSON(apiBase()+"/api/v1/chat/completions", key, req, &resp, callTimeout); err != nil {
		return chatResponse{}, err
	}

	if len(resp.Choices) == 0 {
		return chatResponse{}, errors.New("model returned no choices")
	}

	return resp, nil
}

func handleToolCalls(calls []toolCall, iteration int, messages []chatMessage, trace []toolTrace) ([]chatMessage, []toolTrace) {
	messages = append(messages, chatMessage{
		Role:      "assistant",
		Content:   nil,
		ToolCalls: calls,
	})

	for _, call := range calls {
		output, toolErr := dispatchTool(call)
		tr := toolTrace{
			Iteration: iteration,
			Tool:      call.Function.Name,
			Arguments: clip(call.Function.Arguments, argTraceLimit),
			Result:    clip(output, resultTraceLimit),
		}

		if toolErr != nil {
			tr.Error = toolErr.Error()
			output = "error: " + toolErr.Error()
		}

		trace = append(trace, tr)
		messages = append(messages, chatMessage{
			Role:       "tool",
			Content:    output,
			ToolCallID: call.ID,
		})
	}

	return messages, trace
}

func flattenContent(content any) string {
	switch v := content.(type) {
	case string:
		return v
	case []any:
		var b strings.Builder

		for _, part := range v {
			if m, ok := part.(map[string]any); ok {
				if t, ok := m["text"].(string); ok {
					b.WriteString(t)
				}
			}
		}

		return b.String()
	case nil:
		return ""
	default:
		return fmt.Sprint(v)
	}
}

func buildToolDefs() []toolDef {
	return []toolDef{
		{Type: jsonTypeFunction, Function: toolFunction{
			Name:        "list_channels",
			Description: "List archived Discord channels with count and first/last time. Use to locate where a topic lives.",
			Parameters:  map[string]any{jsonKeyType: jsonTypeObject, jsonKeyProperties: map[string]any{}},
		}},
		{Type: jsonTypeFunction, Function: toolFunction{
			Name: "search_history",
			Description: "Case-insensitive search across the Discord archive. All words in query must match. " +
				"Returns channel, index, time, author, text and optional context. Keep queries short and specific; try synonyms.",
			Parameters: map[string]any{
				jsonKeyType: jsonTypeObject,
				jsonKeyProperties: map[string]any{
					"query":        map[string]any{jsonKeyType: jsonTypeString, jsonKeyDescription: "words to find (all must appear)"},
					jsonKeyChannel: map[string]any{jsonKeyType: jsonTypeString, jsonKeyDescription: "optional channel name filter"},
					"author": map[string]any{
						jsonKeyType:        jsonTypeString,
						jsonKeyDescription: "optional author filter (e.g. .vreid or neroka)",
					},
					"regex":   map[string]any{jsonKeyType: jsonTypeBoolean, jsonKeyDescription: "treat query as case-insensitive regex"},
					"limit":   map[string]any{jsonKeyType: jsonTypeInteger, jsonKeyDescription: "max hits (default 8, max 25)"},
					"context": map[string]any{jsonKeyType: jsonTypeInteger, jsonKeyDescription: "surrounding messages per hit (0-4)"},
				},
				"required": []string{"query"},
			},
		}},
		{Type: jsonTypeFunction, Function: toolFunction{
			Name:        "read_context",
			Description: "Read messages around a search hit by channel name and message index to see what came before and after.",
			Parameters: map[string]any{
				jsonKeyType: jsonTypeObject,
				jsonKeyProperties: map[string]any{
					"channel": map[string]any{jsonKeyType: jsonTypeString, jsonKeyDescription: "channel name from search hit"},
					"index":   map[string]any{jsonKeyType: jsonTypeInteger, jsonKeyDescription: "message index from search hit"},
					"before":  map[string]any{jsonKeyType: jsonTypeInteger, jsonKeyDescription: "messages before (0-10, default 3)"},
					"after":   map[string]any{jsonKeyType: jsonTypeInteger, jsonKeyDescription: "messages after (0-10, default 3)"},
				},
				"required": []string{"channel", "index"},
			},
		}},
	}
}

func dispatchTool(call toolCall) (string, error) {
	switch call.Function.Name {
	case "list_channels":
		data, err := listChannels()

		return marshalToolResult(data, err, "list_channels")
	case "search_history":
		var args searchArgs
		if err := json.Unmarshal([]byte(call.Function.Arguments), &args); err != nil {
			return "", fmt.Errorf("bad arguments: %w", err)
		}

		data, err := searchHistory(args)

		return marshalToolResult(data, err, "search_history")
	case "read_context":
		var args contextArgs
		if err := json.Unmarshal([]byte(call.Function.Arguments), &args); err != nil {
			return "", fmt.Errorf("bad arguments: %w", err)
		}

		data, err := readContext(args)

		return marshalToolResult(data, err, "read_context")
	default:
		return "", fmt.Errorf("unknown tool %q", call.Function.Name)
	}
}

func marshalToolResult[T any](data T, err error, tool string) (string, error) {
	if err != nil {
		return "", err
	}

	raw, err := json.Marshal(data)
	if err != nil {
		return "", fmt.Errorf("encode %s: %w", tool, err)
	}

	return string(raw), nil
}
