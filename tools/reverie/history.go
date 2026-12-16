package main

import (
	"compress/gzip"
	"embed"
	"encoding/json"
	"errors"
	"fmt"
	"io"
	"regexp"
	"strings"
	"sync"
)

//go:embed assets/history/history.json.gz
var historyFS embed.FS

type archive struct {
	Guild         string           `json:"guild"`
	GuildID       string           `json:"guild_id"`
	Source        string           `json:"source"`
	TotalMessages int              `json:"total_messages"`
	Channels      []archiveChannel `json:"channels"`
}

type archiveChannel struct {
	ID       string           `json:"id"`
	Name     string           `json:"name"`
	Count    int              `json:"count"`
	Messages []archiveMessage `json:"messages"`
}

type archiveMessage struct {
	Index       int      `json:"i"`
	Time        string   `json:"time"`
	Author      string   `json:"author"`
	Text        string   `json:"text"`
	Attachments []string `json:"attachments,omitempty"`
	Reactions   []string `json:"reactions,omitempty"`
}

type historyStore struct {
	archive *archive
	once    sync.Once
	loadErr error
}

var store = &historyStore{}

// Appearance is carried by the approved face/body references, never by memory
// text. Historical messages contain many old hair, eye and skin descriptions;
// scrub them before archive text reaches the model so a dream fragment can
// never reinstate a stale look.
var (
	lookHair = regexp.MustCompile(
		`(?i)\b(?:copper|crimson(?:[- ]red)?|strawberry[- ]blonde|blonde|ginger|auburn|` +
			`dark[- ]?brown|black|brown|red|blue|grey|gray|silver|platinum|pink|purple|green)\s+` +
			`(?:wavy|curly|straight|short|long|thick|thin|soft|messy|dark|bright)?\s*` +
			`(?:hair|bob|curls?|waves?|locks?|tresses)\b`,
	)
	lookHairStyle = regexp.MustCompile(
		`(?i)\b(?:short|long|medium|shoulder[- ]length|chin[- ]length|wavy|curly|straight|` +
			`sleek|layered|braided|pixie|bob|tousled)\s+(?:hair|cut|bob|curls?|waves?|locks?|tresses)\b|` +
			`\b(?:pixie|bob)\s+cut\b|\bhairstyle\b|\bhaircut\b|\bbangs?\b|\bfringe\b`,
	)
	lookEyes = regexp.MustCompile(
		`(?i)\b(?:red|reddish|blue|blue[- ]grey|blue[- ]gray|brown|dark|green|hazel|grey|gray|` +
			`black|ice[- ]blue|amber|violet)\s+eyes?\b`,
	)
	lookSkin = regexp.MustCompile(
		`(?i)\b(?:fair|pale|porcelain|golden|tanned|creamy|smooth)\s+skin\b|\bporcelain[- ]skin\b`,
	)
)

func scrubLook(text string) string {
	out := lookHair.ReplaceAllString(text, "her hair")
	out = lookHairStyle.ReplaceAllString(out, "her hair")
	out = lookEyes.ReplaceAllString(out, "her eyes")
	out = lookSkin.ReplaceAllString(out, "her skin")

	return out
}

func (s *historyStore) load() (*archive, error) {
	s.once.Do(func() {
		f, err := historyFS.Open("assets/history/history.json.gz")
		if err != nil {
			s.loadErr = fmt.Errorf("open embedded history: %w", err)

			return
		}

		defer func() { _ = f.Close() }()

		gz, err := gzip.NewReader(f)
		if err != nil {
			s.loadErr = fmt.Errorf("open embedded history gzip: %w", err)

			return
		}

		defer func() { _ = gz.Close() }()

		raw, err := io.ReadAll(gz)
		if err != nil {
			s.loadErr = fmt.Errorf("read embedded history: %w", err)

			return
		}

		var a archive
		if err := json.Unmarshal(raw, &a); err != nil {
			s.loadErr = fmt.Errorf("parse embedded history: %w", err)

			return
		}

		s.archive = &a
	})

	return s.archive, s.loadErr
}

type channelSummary struct {
	Name  string `json:"name"`
	ID    string `json:"id"`
	Count int    `json:"count"`
	First string `json:"first,omitempty"`
	Last  string `json:"last,omitempty"`
}

func listChannels() ([]channelSummary, error) {
	a, err := store.load()
	if err != nil {
		return nil, err
	}

	out := make([]channelSummary, 0, len(a.Channels))
	for _, ch := range a.Channels {
		cs := channelSummary{Name: ch.Name, ID: ch.ID, Count: ch.Count}
		if len(ch.Messages) > 0 {
			cs.First = ch.Messages[0].Time
			cs.Last = ch.Messages[len(ch.Messages)-1].Time
		}

		out = append(out, cs)
	}

	return out, nil
}

type searchArgs struct {
	Query   string `json:"query"`
	Channel string `json:"channel,omitempty"`
	Author  string `json:"author,omitempty"`
	Regex   bool   `json:"regex,omitempty"`
	Limit   int    `json:"limit,omitempty"`
	Context int    `json:"context,omitempty"`
}

type searchHit struct {
	Channel  string   `json:"channel"`
	Index    int      `json:"index"`
	Time     string   `json:"time"`
	Author   string   `json:"author"`
	Text     string   `json:"text"`
	Context  []string `json:"context,omitempty"`
	Attached []string `json:"attachments,omitempty"`
}

func searchHistory(args searchArgs) ([]searchHit, error) {
	a, err := store.load()
	if err != nil {
		return nil, err
	}

	matcher, err := buildMatcher(args)
	if err != nil {
		return nil, err
	}

	limit := clampLimit(args.Limit)
	contextLines := clampContext(args.Context)

	hits := make([]searchHit, 0, limit)

	for _, ch := range a.Channels {
		if !channelMatches(ch, args.Channel) {
			continue
		}

		for i, msg := range ch.Messages {
			if !authorMatches(msg, args.Author) || !matcher(msg) {
				continue
			}

			hits = append(hits, makeHit(ch, i, contextLines))
			if len(hits) >= limit {
				return hits, nil
			}
		}
	}

	return hits, nil
}

func buildMatcher(args searchArgs) (func(archiveMessage) bool, error) {
	query := strings.TrimSpace(args.Query)
	if query == "" && !args.Regex {
		return nil, errors.New("query is required")
	}

	if args.Regex {
		pattern := query
		if !strings.HasPrefix(pattern, "(?i)") {
			pattern = "(?i)" + pattern
		}

		re, err := regexp.Compile(pattern)
		if err != nil {
			return nil, fmt.Errorf("invalid regex: %w", err)
		}

		return func(msg archiveMessage) bool { return re.MatchString(msg.Text) }, nil
	}

	terms := strings.Fields(strings.ToLower(query))

	return func(msg archiveMessage) bool {
		lower := strings.ToLower(msg.Text)
		for _, term := range terms {
			if !strings.Contains(lower, term) {
				return false
			}
		}

		return true
	}, nil
}

func clampLimit(limit int) int {
	if limit <= 0 {
		return defaultToolLimit
	}

	if limit > toolLimitMax {
		return toolLimitMax
	}

	return limit
}

func clampContext(contextLines int) int {
	if contextLines < 0 {
		return 0
	}

	if contextLines > contextMaxLines {
		return contextMaxLines
	}

	return contextLines
}

func channelMatches(ch archiveChannel, filter string) bool {
	filter = strings.ToLower(strings.TrimSpace(filter))
	if filter == "" {
		return true
	}

	return strings.Contains(strings.ToLower(ch.Name), filter) || ch.ID == filter
}

func authorMatches(msg archiveMessage, filter string) bool {
	filter = strings.ToLower(strings.TrimSpace(filter))

	return filter == "" || strings.Contains(strings.ToLower(msg.Author), filter)
}

func makeHit(ch archiveChannel, i, contextLines int) searchHit {
	msg := ch.Messages[i]
	hit := searchHit{
		Channel:  ch.Name,
		Index:    msg.Index,
		Time:     msg.Time,
		Author:   msg.Author,
		Text:     scrubLook(msg.Text),
		Attached: msg.Attachments,
	}

	if contextLines <= 0 {
		return hit
	}

	start := i - contextLines
	if start < 0 {
		start = 0
	}

	end := i + contextLines
	if end >= len(ch.Messages) {
		end = len(ch.Messages) - 1
	}

	for j := start; j <= end; j++ {
		if j == i {
			continue
		}

		ctx := ch.Messages[j]
		hit.Context = append(hit.Context,
			fmt.Sprintf("[%s %s] %s", ctx.Author, ctx.Time, scrubLook(clip(ctx.Text, contextClipLimit))))
	}

	return hit
}

type contextArgs struct {
	Channel string `json:"channel"`
	Index   int    `json:"index"`
	Before  int    `json:"before,omitempty"`
	After   int    `json:"after,omitempty"`
}

type contextResult struct {
	Channel  string   `json:"channel"`
	Index    int      `json:"index"`
	Messages []string `json:"messages"`
}

func readContext(args contextArgs) (contextResult, error) {
	a, err := store.load()
	if err != nil {
		return contextResult{}, err
	}

	found, err := findChannel(a, args.Channel)
	if err != nil {
		return contextResult{}, err
	}

	pos, err := findMessageIndex(found, args.Index)
	if err != nil {
		return contextResult{}, err
	}

	before := clampInt(args.Before, 0, contextReadMax, contextDefault)
	after := clampInt(args.After, 0, contextReadMax, contextDefault)

	return buildContext(found, pos, before, after), nil
}

func findChannel(a *archive, channel string) (*archiveChannel, error) {
	name := strings.ToLower(strings.TrimSpace(channel))
	if name == "" {
		return nil, errors.New("channel is required")
	}

	for i := range a.Channels {
		ch := &a.Channels[i]
		if strings.EqualFold(strings.TrimSpace(ch.Name), strings.TrimSpace(channel)) ||
			strings.ToLower(ch.Name) == name || ch.ID == strings.TrimSpace(channel) {
			return ch, nil
		}
	}

	return nil, fmt.Errorf("unknown channel %q", channel)
}

func findMessageIndex(ch *archiveChannel, index int) (int, error) {
	for i, msg := range ch.Messages {
		if msg.Index == index {
			return i, nil
		}
	}

	return -1, fmt.Errorf("no message with index %d in channel %s (0..%d)",
		index, ch.Name, len(ch.Messages)-1)
}

func buildContext(ch *archiveChannel, pos, before, after int) contextResult {
	start := pos - before
	if start < 0 {
		start = 0
	}

	end := pos + after
	if end >= len(ch.Messages) {
		end = len(ch.Messages) - 1
	}

	msgs := make([]string, 0, end-start+1)
	for j := start; j <= end; j++ {
		m := ch.Messages[j]

		line := fmt.Sprintf("#%d [%s] %s: %s", m.Index, m.Time, m.Author, scrubLook(clip(m.Text, contextReadLimit)))
		if len(m.Attachments) > 0 {
			line += " {attachments: " + strings.Join(m.Attachments, ", ") + "}"
		}

		msgs = append(msgs, line)
	}

	return contextResult{Channel: ch.Name, Index: ch.Messages[pos].Index, Messages: msgs}
}

func clampInt(v, lo, hi, fallback int) int {
	if v == 0 {
		return fallback
	}

	if v < lo {
		return lo
	}

	if v > hi {
		return hi
	}

	return v
}

func clip(s string, n int) string {
	s = strings.TrimSpace(s)
	if len(s) <= n {
		return s
	}

	// clip on a rune boundary
	r := []rune(s)
	if len(r) <= n {
		return s
	}

	return string(r[:n]) + "…"
}

func archiveStats() (int, int, error) {
	a, err := store.load()
	if err != nil {
		return 0, 0, err
	}

	total := 0
	for _, ch := range a.Channels {
		total += len(ch.Messages)
	}

	return len(a.Channels), total, nil
}
