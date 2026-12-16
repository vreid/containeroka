package main

import (
	"context"
	"encoding/json"
	"errors"
	"fmt"
	"io"
	"os"
	"strings"

	"github.com/urfave/cli/v3"
)

const (
	exitOK    = 0
	exitError = 1
	exitUsage = 2
)

type options struct {
	request     string
	outDir      string
	name        string
	preset      string
	delivery    string
	effort      string
	model       string
	maxTokens   int
	promptsDir  string
	metadataDir string
	dryRun      bool
	jsonOutput  bool
	noLLM       bool
}

type appExitError struct {
	msg  string
	code int
}

func (e *appExitError) Error() string {
	return e.msg
}

func (e *appExitError) ExitCode() int {
	return e.code
}

func main() {
	os.Exit(runMain(os.Args))
}

func runMain(args []string) int {
	if wantsHelp(args) {
		printUsage(os.Stdout, fullHelpRequested())

		return exitOK
	}

	cmd := newCommand(os.Stderr)

	err := cmd.Run(context.Background(), args)
	if err == nil {
		return exitOK
	}

	var exitErr *appExitError
	if errors.As(err, &exitErr) {
		if exitErr.Error() != "" {
			writeLine(os.Stderr, "vox: "+exitErr.Error()+"\n")
		}

		return exitErr.ExitCode()
	}

	writeLine(os.Stderr, "vox: "+err.Error()+"\n")

	return exitError
}

func newCommand(stderr io.Writer) *cli.Command {
	return &cli.Command{
		Name:            "vox",
		Usage:           "Neroka's voice",
		UsageText:       `vox "wish oppa good night"`,
		Description:     minimalHelpText,
		HideHelp:        true,
		HideHelpCommand: true,
		Writer:          os.Stdout,
		ErrWriter:       stderr,
		Flags:           buildFlags(),
		Action:          runAction,
	}
}

func wantsHelp(args []string) bool {
	for _, arg := range args[1:] {
		if arg == "--" {
			break
		}

		switch arg {
		case "-h", "--help", "--usage", "-help", "-usage":
			return true
		}
	}

	return false
}

func buildFlags() []cli.Flag {
	return []cli.Flag{
		&cli.StringFlag{Name: "out", Value: ".", Usage: "output directory"},
		&cli.StringFlag{Name: "name", Usage: "base filename"},
		&cli.StringFlag{Name: "preset", Usage: "force a voice preset (english, korean)"},
		&cli.StringFlag{Name: "delivery", Usage: "force a delivery id (neutral, intimate, playful, ...)"},
		&cli.StringFlag{Name: "model", Value: defaultModel, Usage: "speech-writing model id"},
		&cli.StringFlag{Name: "effort", Value: defaultEffort, Usage: "reasoning effort: low, high, max"},
		&cli.IntFlag{Name: "max-tokens", Value: defaultTokens, Usage: "max tokens for the speech writer"},
		&cli.StringFlag{Name: "prompts-dir", Usage: "directory with system/ and user/ markdown prompts"},
		&cli.StringFlag{Name: "metadata-dir", Usage: "private metadata directory"},
		&cli.BoolFlag{Name: "no-llm", Usage: "skip the speech writer; speak the request text as-is"},
		&cli.BoolFlag{Name: "dry-run", Usage: "show the prompts without calling the APIs"},
		&cli.BoolFlag{Name: "json", Usage: "print a JSON result object"},
	}
}

func runAction(_ context.Context, cmd *cli.Command) error {
	opts, err := optionsFromCommand(cmd)
	if err != nil {
		return newExitError(err.Error(), exitUsage)
	}

	res, err := execute(opts)
	if err != nil {
		return err
	}

	return emitResult(opts, res)
}

func optionsFromCommand(cmd *cli.Command) (options, error) {
	opts := options{
		request:     strings.TrimSpace(strings.Join(cmd.Args().Slice(), " ")),
		outDir:      cmd.String("out"),
		name:        cmd.String("name"),
		preset:      cmd.String("preset"),
		delivery:    cmd.String("delivery"),
		effort:      cmd.String("effort"),
		model:       cmd.String("model"),
		maxTokens:   cmd.Int("max-tokens"),
		promptsDir:  cmd.String("prompts-dir"),
		metadataDir: cmd.String("metadata-dir"),
		dryRun:      cmd.Bool("dry-run"),
		jsonOutput:  cmd.Bool("json"),
		noLLM:       cmd.Bool("no-llm"),
	}

	return opts, validateOptions(opts)
}

func validateOptions(opts options) error {
	if opts.request == "" {
		return errors.New("a request is required, e.g. vox \"wish oppa good night\"")
	}

	switch opts.effort {
	case "low", "high", "max":
	default:
		return fmt.Errorf("invalid --effort %q (allowed: low, high, max)", opts.effort)
	}

	if opts.maxTokens < tokenMin || opts.maxTokens > tokenMax {
		return fmt.Errorf("--max-tokens must be %d..%d", tokenMin, tokenMax)
	}

	cat, err := loadVoiceCatalog()
	if err != nil {
		return err
	}

	if opts.preset != "" {
		if _, err := cat.voice(opts.preset); err != nil {
			return err
		}
	}

	if opts.delivery != "" {
		if _, err := cat.delivery(opts.delivery); err != nil {
			return err
		}
	}

	return nil
}

func newExitError(msg string, code int) error {
	return &appExitError{msg: msg, code: code}
}

type publicResult struct {
	AudioPath string `json:"audio_path,omitempty"`
	DryRun    bool   `json:"dry_run,omitempty"`
}

func emitResult(opts options, res result) error {
	if opts.jsonOutput {
		enc := json.NewEncoder(os.Stdout)
		enc.SetIndent("", jsonIndent)

		if err := enc.Encode(publicResult{AudioPath: res.AudioPath, DryRun: res.DryRun}); err != nil {
			return fmt.Errorf("encode result: %w", err)
		}

		return nil
	}

	if opts.dryRun {
		writeLine(os.Stdout, "dry-run\n")

		return nil
	}

	writeLine(os.Stdout, res.AudioPath+"\n")

	return nil
}

func writeLine(w io.Writer, s string) {
	_, _ = io.WriteString(w, s)
}
