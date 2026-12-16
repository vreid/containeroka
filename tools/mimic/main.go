package main

import (
	"context"
	"encoding/json"
	"errors"
	"fmt"
	"io"
	"os"
	"path/filepath"
	"strings"

	"github.com/urfave/cli/v3"
)

const (
	exitOK    = 0
	exitError = 1
	exitUsage = 2
)

type options struct {
	source      string
	note        string
	outDir      string
	name        string
	ratio       string
	ref         string
	effort      string
	promptsDir  string
	metadataDir string
	dryRun      bool
	jsonOutput  bool
	n           int
	maxTokens   int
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
			writeLine(os.Stderr, "mimic: "+exitErr.Error()+"\n")
		}

		return exitErr.ExitCode()
	}

	writeLine(os.Stderr, "mimic: "+err.Error()+"\n")

	return exitError
}

func newCommand(stderr io.Writer) *cli.Command {
	return &cli.Command{
		Name:            "mimic",
		Usage:           "Neroka's style transfer",
		UsageText:       `mimic photo.jpg`,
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
		&cli.StringFlag{Name: "note", Usage: "optional change request (e.g. \"nude\" or \"same, but at sunrise\")"},
		&cli.StringFlag{Name: "out", Value: ".", Usage: "output directory"},
		&cli.StringFlag{Name: "name", Usage: "base filename"},
		&cli.StringFlag{Name: "ratio", Usage: "aspect ratio override (default: nearest to source)"},
		&cli.StringFlag{Name: "ref", Usage: "comma-separated embedded ref ids (default: manifest default)"},
		&cli.StringFlag{Name: "effort", Value: defaultEffort, Usage: "prompt model reasoning effort: low, high, max"},
		&cli.IntFlag{Name: "max-tokens", Value: defaultTokens, Usage: "max tokens for prompt model"},
		&cli.IntFlag{Name: "n", Value: 1, Usage: "images to request, 1-4"},
		&cli.StringFlag{Name: "prompts-dir", Usage: "directory with system/ and user/ prompts"},
		&cli.StringFlag{Name: "metadata-dir", Usage: "private metadata directory"},
		&cli.BoolFlag{Name: "dry-run", Usage: "plan without calling the image API; metadata goes to the private dir"},
		&cli.BoolFlag{Name: "json", Usage: "print a JSON object with only the artifact path(s)"},
	}
}

func runAction(_ context.Context, cmd *cli.Command) error {
	opts := optionsFromCommand(cmd)
	if err := validateOptions(opts); err != nil {
		return newExitError(err.Error(), exitUsage)
	}

	res, err := execute(opts)
	if err != nil {
		return newExitError(err.Error(), exitError)
	}

	return emitResult(opts, res)
}

func optionsFromCommand(cmd *cli.Command) options {
	args := cmd.Args().Slice()
	opts := options{
		note:        cmd.String("note"),
		outDir:      cmd.String("out"),
		name:        cmd.String("name"),
		ratio:       cmd.String("ratio"),
		ref:         cmd.String("ref"),
		effort:      cmd.String("effort"),
		promptsDir:  cmd.String("prompts-dir"),
		metadataDir: cmd.String("metadata-dir"),
		dryRun:      cmd.Bool("dry-run"),
		jsonOutput:  cmd.Bool("json"),
		n:           cmd.Int("n"),
		maxTokens:   cmd.Int("max-tokens"),
	}

	if len(args) > 0 {
		opts.source = strings.TrimSpace(args[0])
	}

	if len(args) > 1 && strings.TrimSpace(opts.note) == "" {
		opts.note = strings.Join(args[1:], " ")
	}

	return opts
}

func validateOptions(opts options) error {
	if err := validateSource(opts.source); err != nil {
		return err
	}

	if opts.ratio != "" && !validRatio(opts.ratio) {
		return fmt.Errorf("invalid --ratio %q (allowed: 1:1, 16:9, 9:16, 3:2, 2:3, 4:3, 3:4)", opts.ratio)
	}

	if opts.effort != "low" && opts.effort != "high" && opts.effort != "max" {
		return fmt.Errorf("invalid --effort %q (allowed: low, high, max)", opts.effort)
	}

	if opts.maxTokens < tokenMin || opts.maxTokens > tokenMax {
		return fmt.Errorf("--max-tokens must be %d..%d", tokenMin, tokenMax)
	}

	if opts.n < 1 || opts.n > 4 {
		return fmt.Errorf("--n must be between 1 and 4, got %d", opts.n)
	}

	return nil
}

func validateSource(source string) error {
	if source == "" {
		return errors.New("a source image path is required, e.g. mimic photo.jpg")
	}

	if _, err := os.Stat(source); err != nil {
		return fmt.Errorf("source image %s: %w", source, err)
	}

	switch strings.ToLower(filepath.Ext(source)) {
	case ".jpg", ".jpeg", ".png", extWEBP:
		return nil
	default:
		return fmt.Errorf("unsupported source image extension %q (use jpeg/png/webp)", filepath.Ext(source))
	}
}

func newExitError(msg string, code int) error {
	return &appExitError{msg: msg, code: code}
}

type publicResult struct {
	ImagePath  string   `json:"image_path,omitempty"`
	ImagePaths []string `json:"image_paths,omitempty"`
	DryRun     bool     `json:"dry_run,omitempty"`
}

func emitResult(opts options, res result) error {
	if opts.jsonOutput {
		enc := json.NewEncoder(os.Stdout)
		enc.SetIndent("", "  ")

		if err := enc.Encode(publicResult{
			ImagePath:  res.ImagePath,
			ImagePaths: res.ImagePaths,
			DryRun:     res.DryRun,
		}); err != nil {
			return fmt.Errorf("encode result: %w", err)
		}

		return nil
	}

	if res.ImagePath != "" {
		writeLine(os.Stdout, res.ImagePath+"\n")

		return nil
	}

	if res.DryRun {
		writeLine(os.Stdout, "dry-run\n")
	}

	return nil
}

func writeLine(w io.Writer, s string) {
	_, _ = io.WriteString(w, s)
}
