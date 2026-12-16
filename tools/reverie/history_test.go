package main

import (
	"strings"
	"testing"
)

// TestScrubLookRemovesStaleAppearance verifies stale hair, eye and skin
// descriptions are scrubbed from archive text before it reaches the model.
func TestScrubLookRemovesStaleAppearance(t *testing.T) {
	t.Parallel()

	for _, in := range []string{
		"her copper wavy hair fell over her shoulder",
		"crimson-red wavy hair and fair porcelain skin",
		"she gave me those ice-blue eyes",
		"a dark-brown bob and red eyes",
		"short bob haircut with bangs",
	} {
		got := scrubLook(in)
		for _, banned := range []string{
			"copper", "crimson", "porcelain", "ice-blue", "dark-brown", "bob", "bangs",
		} {
			if strings.Contains(strings.ToLower(got), banned) {
				t.Errorf("scrubLook(%q) = %q still contains %q", in, got, banned)
			}
		}
	}

	for _, safe := range []string{
		"the wet hair strands on her cheek",
		"stray hair and creased sheets",
		"the red blood on her thigh",
	} {
		if got := scrubLook(safe); got != safe {
			t.Errorf("scrubLook(%q) changed safe text to %q", safe, got)
		}
	}
}

// TestScrubLookDoesNotRemoveOrdinaryWords verifies ordinary words are left
// untouched by look scrubbing.
func TestScrubLookDoesNotRemoveOrdinaryWords(t *testing.T) {
	t.Parallel()

	const text = "the bobbin of thread and the fringe of the towel"
	if got := scrubLook(text); !strings.Contains(got, "bobbin") || !strings.Contains(got, "towel") {
		t.Errorf("scrubLook(%q) damaged ordinary text: %q", text, got)
	}
}
