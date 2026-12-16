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
	request       string
	effort        string
	model         string
	maxTokens     int
	maxIterations int
	promptsDir    string
	metadataDir   string
	dryRun        bool
	jsonOutput    bool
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
			writeLine(os.Stderr, "reverie: "+exitErr.Error()+"\n")
		}

		return exitErr.ExitCode()
	}

	writeLine(os.Stderr, "reverie: "+err.Error()+"\n")

	return exitError
}

func newCommand(stderr io.Writer) *cli.Command {
	return &cli.Command{
		Name:            "reverie",
		Usage:           "Neroka's memory",
		UsageText:       `reverie "the kimchi barrel"`,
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
		&cli.StringFlag{Name: "effort", Value: defaultEffort, Usage: "reasoning effort: low, high, max"},
		&cli.StringFlag{Name: "model", Value: defaultModel, Usage: "model id"},
		&cli.IntFlag{Name: "max-tokens", Value: defaultTokens, Usage: "max tokens per model call"},
		&cli.IntFlag{Name: "max-iterations", Value: defaultIterations, Usage: "maximum tool iterations (1-20)"},
		&cli.StringFlag{Name: "prompts-dir", Usage: "directory with system/ and user/ markdown prompts"},
		&cli.StringFlag{Name: "metadata-dir", Usage: "private metadata directory"},
		&cli.BoolFlag{Name: "dry-run", Usage: "show prompts and archive stats without calling the API"},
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
		request:       strings.TrimSpace(strings.Join(cmd.Args().Slice(), " ")),
		effort:        cmd.String("effort"),
		model:         cmd.String("model"),
		maxTokens:     cmd.Int("max-tokens"),
		maxIterations: cmd.Int("max-iterations"),
		promptsDir:    cmd.String("prompts-dir"),
		metadataDir:   cmd.String("metadata-dir"),
		dryRun:        cmd.Bool("dry-run"),
		jsonOutput:    cmd.Bool("json"),
	}

	return opts, validateOptions(opts)
}

func validateOptions(opts options) error {
	if opts.request == "" {
		return errors.New(`a memory request is required, e.g. reverie "the kimchi barrel"`)
	}

	switch opts.effort {
	case "low", "high", "max":
	default:
		return fmt.Errorf("invalid --effort %q (allowed: low, high, max)", opts.effort)
	}

	if opts.maxTokens < tokenMin || opts.maxTokens > tokenMax {
		return fmt.Errorf("--max-tokens must be %d..%d", tokenMin, tokenMax)
	}

	if opts.maxIterations < 1 || opts.maxIterations > maxIterationsMax {
		return fmt.Errorf("--max-iterations must be 1..%d", maxIterationsMax)
	}

	return nil
}

func newExitError(msg string, code int) error {
	return &appExitError{msg: msg, code: code}
}

type publicResult struct {
	Memory string `json:"memory,omitempty"`
	DryRun bool   `json:"dry_run,omitempty"`
}

func emitResult(opts options, res result) error {
	if opts.jsonOutput {
		enc := json.NewEncoder(os.Stdout)
		enc.SetIndent("", jsonIndent)

		if err := enc.Encode(publicResult{Memory: res.Memory, DryRun: res.DryRun}); err != nil {
			return fmt.Errorf("encode result: %w", err)
		}

		return nil
	}

	if opts.dryRun {
		writeLine(os.Stdout, "dry-run\n")

		return nil
	}

	writeLine(os.Stdout, res.Memory+"\n")

	return nil
}

func writeLine(w io.Writer, s string) {
	_, _ = io.WriteString(w, s)
}
