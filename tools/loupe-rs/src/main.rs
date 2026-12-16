//! loupe — Neroka's uncensored image describer.

mod config;
mod describe;
mod metadata;
mod prompts;
mod usage;

use std::env;
use std::io::{self, Write};
use std::path::Path;
use std::process::ExitCode;

use clap::{CommandFactory, Parser};
use serde::Serialize;

use crate::config::{DEFAULT_EFFORT, DEFAULT_MODEL, DEFAULT_TOKENS, TOKEN_MAX, TOKEN_MIN};
use crate::describe::{Options, execute, json_indent};
use crate::usage::{FULL_USAGE_TEXT, MINIMAL_HELP_TEXT, full_help_requested};

const EXIT_OK: u8 = 0;
const EXIT_ERROR: u8 = 1;
const EXIT_USAGE: u8 = 2;

#[derive(Debug, Parser)]
#[command(
    name = "loupe",
    about = "Neroka's eyes",
    disable_help_flag = true,
    disable_help_subcommand = true,
    override_usage = "loupe \"what's she wearing?\" photo.jpg"
)]
struct Cli {
    /// Kimi reasoning effort: low, high, max
    #[arg(long, default_value = DEFAULT_EFFORT)]
    effort: String,

    /// Model id
    #[arg(long, default_value = DEFAULT_MODEL)]
    model: String,

    /// Max answer tokens
    #[arg(long, default_value_t = DEFAULT_TOKENS, value_parser = clap::value_parser!(u32).range(i64::from(TOKEN_MIN)..=i64::from(TOKEN_MAX)))]
    max_tokens: u32,

    /// Directory with system/ and user/ markdown prompts
    #[arg(long)]
    prompts_dir: Option<String>,

    /// Private metadata directory
    #[arg(long)]
    metadata_dir: Option<String>,

    /// Show prompts without calling the API
    #[arg(long)]
    dry_run: bool,

    /// Print a JSON result object
    #[arg(long = "json")]
    json_output: bool,

    /// Help / usage
    #[arg(short = 'h', long = "help", alias = "usage", hide = true, action = clap::ArgAction::SetTrue)]
    help: bool,

    /// Positional question and image paths
    #[arg(trailing_var_arg = true, allow_hyphen_values = true, num_args = 0..)]
    args: Vec<String>,
}

#[derive(Serialize)]
struct PublicResult {
    #[serde(skip_serializing_if = "String::is_empty")]
    answer: String,
    #[serde(skip_serializing_if = "is_false")]
    dry_run: bool,
}

fn is_false(value: &bool) -> bool {
    !*value
}

fn looks_like_image(path: &str) -> bool {
    if !Path::new(path).exists() {
        return false;
    }

    let ext = Path::new(path)
        .extension()
        .and_then(|ext| ext.to_str())
        .map(str::to_ascii_lowercase)
        .unwrap_or_default();

    matches!(
        ext.as_str(),
        "jpg" | "jpeg" | "png" | "webp" | "gif" | "bmp"
    )
}

fn split_positional(args: &[String]) -> Result<(String, Vec<String>), String> {
    if args.is_empty() {
        return Err("an image path is required".to_owned());
    }

    let mut iter = args.iter();
    let first = iter.next().cloned().unwrap_or_default();
    let mut question = String::new();
    let mut images = Vec::new();

    if args.len() > 1 && !looks_like_image(&first) {
        question = first;
    } else {
        images.push(first);
    }
    images.extend(iter.cloned());

    if images.is_empty() {
        return Err("an image path is required".to_owned());
    }

    Ok((question, images))
}

fn parse_options() -> Result<Options, (String, u8)> {
    let cli = Cli::parse();
    let (question, images) = split_positional(&cli.args).map_err(|err| (err, EXIT_USAGE))?;

    if !matches!(cli.effort.as_str(), "low" | "high" | "max") {
        return Err((
            format!(
                "invalid --effort {:?} (allowed: low, high, max)",
                cli.effort
            ),
            EXIT_USAGE,
        ));
    }
    if cli.max_tokens < TOKEN_MIN || cli.max_tokens > TOKEN_MAX {
        return Err((
            format!("--max-tokens must be {TOKEN_MIN}..{TOKEN_MAX}"),
            EXIT_USAGE,
        ));
    }
    for image in &images {
        if !Path::new(image).exists() {
            return Err((format!("image {image}: file not found"), EXIT_USAGE));
        }
    }

    Ok(Options {
        question,
        images,
        effort: cli.effort,
        model: cli.model,
        max_tokens: cli.max_tokens,
        prompts_dir: cli.prompts_dir,
        metadata_dir: cli.metadata_dir,
        dry_run: cli.dry_run,
        json_output: cli.json_output,
    })
}

fn emit_result(opts: &Options, res: &describe::ResultData) -> Result<(), String> {
    if opts.json_output {
        let public = PublicResult {
            answer: res.answer.clone(),
            dry_run: res.dry_run,
        };
        let body =
            serde_json::to_string_pretty(&public).map_err(|err| format!("encode result: {err}"))?;
        let _ = json_indent();
        println!("{body}");
        return Ok(());
    }

    if opts.dry_run {
        println!("dry-run");
        return Ok(());
    }

    println!("{}", res.answer);
    Ok(())
}

fn print_usage() {
    let text = if full_help_requested() {
        FULL_USAGE_TEXT
    } else {
        MINIMAL_HELP_TEXT
    };
    print!("{text}");
    let _ = io::stdout().flush();
}

fn main() -> ExitCode {
    let args: Vec<String> = env::args().collect();
    if args.iter().skip(1).any(|arg| {
        matches!(
            arg.as_str(),
            "-h" | "--help" | "--usage" | "-help" | "-usage"
        )
    }) {
        print_usage();
        return ExitCode::from(EXIT_OK);
    }

    Cli::command().debug_assert();

    let opts = match parse_options() {
        Ok(opts) => opts,
        Err((message, code)) => {
            eprintln!("loupe: {message}");
            return ExitCode::from(code);
        }
    };

    let res = match execute(&opts) {
        Ok(res) => res,
        Err(err) => {
            eprintln!("loupe: {err}");
            return ExitCode::from(EXIT_ERROR);
        }
    };

    match emit_result(&opts, &res) {
        Ok(()) => ExitCode::from(EXIT_OK),
        Err(message) => {
            eprintln!("loupe: {message}");
            ExitCode::from(EXIT_ERROR)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn splits_question_and_image() {
        let args = vec!["what is this?".to_owned(), "photo.jpg".to_owned()];
        // photo.jpg does not exist in tests, so looks_like_image is false.
        let (question, images) = split_positional(&args).unwrap();
        assert_eq!(question, "what is this?");
        assert_eq!(images, vec!["photo.jpg"]);
    }

    #[test]
    fn rejects_empty_arguments() {
        assert!(split_positional(&[]).is_err());
    }

    #[test]
    fn detects_supported_extensions() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("a.PNG");
        std::fs::write(&path, b"x").unwrap();
        assert!(looks_like_image(path.to_str().unwrap()));
    }
}
