//! photobooth — Neroka's photo booth CLI.

mod config;
mod execute;
mod metadata;
mod modifiers;
mod prompt;
mod prompt_validation;
mod prompts;
mod refs;
mod usage;

use std::env;
use std::process::ExitCode;

use clap::{CommandFactory, Parser};
use serde::Serialize;

use crate::config::{DEFAULT_EFFORT, DEFAULT_PROVIDER};
use crate::execute::{Options, ResultData, execute, valid_effort};
use crate::modifiers::{DEFAULT_MOD_MAX, DEFAULT_MOD_MIN};
use crate::prompt::{DEFAULT_RATIO, valid_ratio};
use crate::usage::{FULL_USAGE_TEXT, MINIMAL_HELP_TEXT, full_help_requested};

const EXIT_OK: u8 = 0;
const EXIT_ERROR: u8 = 1;
const EXIT_USAGE: u8 = 2;

#[derive(Debug, Parser)]
#[command(
    name = "photobooth",
    about = "Neroka's photo booth",
    disable_help_flag = true,
    disable_help_subcommand = true,
    override_usage = "photobooth \"me at a beach\""
)]
struct Cli {
    /// Output directory
    #[arg(long, default_value = ".")]
    out: String,

    /// Base filename
    #[arg(long)]
    name: Option<String>,

    /// Aspect ratio override
    #[arg(long, default_value = DEFAULT_RATIO)]
    ratio: String,

    /// Comma-separated embedded ref ids
    #[arg(long = "ref", alias = "ref-ids", default_value = "")]
    ref_ids: String,

    /// Prompt model reasoning effort: low, high, max
    #[arg(long, default_value = DEFAULT_EFFORT)]
    effort: String,

    /// Image endpoint: nanogpt, nanogpt-legacy
    #[arg(long, default_value = DEFAULT_PROVIDER)]
    provider: String,

    /// Private metadata directory
    #[arg(long)]
    metadata_dir: Option<String>,

    /// Directory with system/ and user/ markdown prompts
    #[arg(long)]
    prompts_dir: Option<String>,

    /// Force an expression
    #[arg(long, default_value = "")]
    expression: String,

    /// Pick a random expression from the predefined set
    #[arg(long)]
    random_expression: bool,

    /// Disable random modifiers
    #[arg(long)]
    no_modifiers: bool,

    /// Minimum modifier categories to pick
    #[arg(long, default_value_t = i64::from(DEFAULT_MOD_MIN))]
    modifiers_min: i64,

    /// Maximum modifier categories to pick
    #[arg(long, default_value_t = i64::from(DEFAULT_MOD_MAX))]
    modifiers_max: i64,

    /// Plan without calling the image API
    #[arg(long)]
    dry_run: bool,

    /// Print a JSON object with only the artifact path(s)
    #[arg(long = "json")]
    json_output: bool,

    /// Images to request, 1-4
    #[arg(long, default_value_t = 1)]
    n: u32,

    /// Show help/usage
    #[arg(short = 'h', long = "help", alias = "usage", hide = true, action = clap::ArgAction::SetTrue)]
    help: bool,

    /// Request phrase
    #[arg(trailing_var_arg = true, allow_hyphen_values = true, num_args = 0..)]
    request: Vec<String>,
}

#[derive(Debug, Serialize)]
struct PublicResult {
    #[serde(skip_serializing_if = "String::is_empty")]
    image_path: String,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    image_paths: Vec<String>,
    #[serde(skip_serializing_if = "is_false")]
    dry_run: bool,
}

fn is_false(value: &bool) -> bool {
    !*value
}

fn parse_options() -> Result<Options, (String, u8)> {
    let cli = Cli::parse();
    let request = cli.request.join(" ").trim().to_owned();
    if request.is_empty() {
        return Err(("a request is required".to_owned(), EXIT_USAGE));
    }
    if !(1..=4).contains(&cli.n) {
        return Err((
            format!("--n must be between 1 and 4, got {}", cli.n),
            EXIT_USAGE,
        ));
    }
    if !cli.ratio.is_empty() && !valid_ratio(&cli.ratio) {
        return Err((
            format!(
                "invalid --ratio {:?} (allowed: 1:1, 16:9, 9:16, 3:2, 2:3, 4:3, 3:4)",
                cli.ratio
            ),
            EXIT_USAGE,
        ));
    }
    if !cli.expression.is_empty() && cli.random_expression {
        return Err((
            "--expression and --random-expression are mutually exclusive".to_owned(),
            EXIT_USAGE,
        ));
    }
    if !valid_effort(&cli.effort) {
        return Err((
            format!(
                "invalid --effort {:?} (allowed: low, high, max)",
                cli.effort
            ),
            EXIT_USAGE,
        ));
    }
    let provider = config::provider_or_default(&cli.provider);
    if !config::valid_provider(&provider) {
        return Err((
            format!(
                "invalid --provider {:?} (allowed: nanogpt, nanogpt-legacy)",
                cli.provider
            ),
            EXIT_USAGE,
        ));
    }
    if cli.modifiers_min < 0 || cli.modifiers_max < 0 || cli.modifiers_min > cli.modifiers_max {
        return Err((
            format!(
                "invalid modifier range: --modifiers-min {} --modifiers-max {}",
                cli.modifiers_min, cli.modifiers_max
            ),
            EXIT_USAGE,
        ));
    }

    Ok(Options {
        request,
        out_dir: cli.out,
        name: cli.name.unwrap_or_default(),
        ratio: cli.ratio,
        ref_ids: cli.ref_ids,
        effort: cli.effort,
        provider: cli.provider,
        metadata_dir: cli.metadata_dir,
        prompts_dir: cli.prompts_dir,
        expression: cli.expression,
        random_expression: cli.random_expression,
        dry_run: cli.dry_run,
        json_output: cli.json_output,
        no_modifiers: cli.no_modifiers,
        modifier_min: cli.modifiers_min,
        modifier_max: cli.modifiers_max,
        n: cli.n,
    })
}

fn emit_result(opts: &Options, res: &ResultData) -> Result<(), String> {
    if opts.json_output {
        let public = PublicResult {
            image_path: res.image_path.clone(),
            image_paths: res.image_paths.clone(),
            dry_run: res.dry_run,
        };
        let body =
            serde_json::to_string_pretty(&public).map_err(|err| format!("encode result: {err}"))?;
        println!("{body}");
        return Ok(());
    }
    if !res.image_path.is_empty() {
        println!("{}", res.image_path);
        return Ok(());
    }
    if res.dry_run {
        println!("dry-run");
    }
    Ok(())
}

fn print_usage() {
    let text = if full_help_requested() {
        FULL_USAGE_TEXT
    } else {
        MINIMAL_HELP_TEXT
    };
    print!("{text}");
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
            eprintln!("photobooth: {message}");
            return ExitCode::from(code);
        }
    };
    let res = match execute(&opts) {
        Ok(res) => res,
        Err(err) => {
            eprintln!("photobooth: {err:#}");
            return ExitCode::from(EXIT_ERROR);
        }
    };
    match emit_result(&opts, &res) {
        Ok(()) => ExitCode::from(EXIT_OK),
        Err(message) => {
            eprintln!("photobooth: {message}");
            ExitCode::from(EXIT_ERROR)
        }
    }
}

#[cfg(test)]
mod tests {
    use crate::prompt_validation::{
        enforce_prompt_constraints, repair_prompt, validate_generated_prompt,
    };

    #[test]
    fn rejects_known_bad_prompts() {
        let cases = [
            "She lies on the bed, looking into the phone while her other hand holds the phone.",
            "This is a vertical 3:4 arm's-length selfie with the phone held above her chest.",
            "One hand is between her thighs, rubbing herself through her panties.",
            "She wears cotton panties pulled aside to reveal bare hips.",
            "Her cotton panties have a cutout and ripped fabric.",
            "She lies back on the bed, her hand braced on his chest, his fingers on her hip.",
            "She straddles him on the bed, looking up into his eyes.",
            "The woman straddles a low DSLR camera in a cowgirl pose, knees planted on either side of the lens.",
            "She holds the camera against her hip and presses against the lens.",
        ];
        for prompt in cases {
            assert!(
                !validate_generated_prompt(prompt).is_empty(),
                "expected issues for {prompt:?}"
            );
        }
    }

    #[test]
    fn accepts_clean_prompt() {
        let prompt = "The woman from the reference image lies on her back on an unmade bed. \
            A camera on a dresser takes the picture on a timer and is cropped out of frame. \
            One hand rests between her thighs on the outside of intact opaque cotton panties, \
            with no holes, cutouts, rips, tears, or pulled-aside fabric. \
            Natural sensor noise, uneven focus, and creased sheets give it an amateur snapshot look. \
            No visible phone or camera. vertical 3:4.";
        assert_eq!(validate_generated_prompt(prompt), Vec::<String>::new());
    }

    #[test]
    fn accepts_camera_story_with_facing_phrase() {
        let prompt = "The woman from the reference image sits on a bed. \
            A camera propped on a dresser facing her with a timer; the device remains outside the frame. \
            vertical 3:4.";
        assert_eq!(validate_generated_prompt(prompt), Vec::<String>::new());
    }

    #[test]
    fn rejects_invented_hair_and_missing_camera_story() {
        for prompt in [
            "The woman with long copper hair sits on a bed. A camera on a dresser with a timer. vertical 3:4.",
            "The woman with a short bob cut sits on a bed. A camera on a dresser with a timer. vertical 3:4.",
            "The woman from the reference image sits on a bed, natural light. vertical 3:4.",
            "A young Korean woman sits on a bed. A camera on a dresser with a timer. vertical 3:4.",
        ] {
            assert!(
                !validate_generated_prompt(prompt).is_empty(),
                "expected issues for {prompt:?}"
            );
        }
    }

    #[test]
    fn repairs_through_underwear() {
        let got = repair_prompt(
            "The woman lies on a bed. A camera on a dresser takes the picture on a timer and is cropped out of frame. One hand between her thighs, rubbing herself through her panties.",
        );
        assert!(
            validate_generated_prompt(&got).is_empty(),
            "repaired invalid: {got}"
        );
    }

    #[test]
    fn enforces_underwear_constraint_when_needed() {
        let out = enforce_prompt_constraints("She wears plain cotton panties.");
        assert!(
            out.to_lowercase()
                .contains("intact, opaque, and fully covering")
        );
    }
}
