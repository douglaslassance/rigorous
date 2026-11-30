use clap::{Args, Parser, Subcommand};
use rigorous::check::Category;
use rigorous::classify;
use rigorous::commands::{self, Mode};
use std::path::PathBuf;
use std::process::ExitCode;

#[derive(Parser)]
#[command(version, about = "Rigging tools for GLB characters")]
struct Cli {
    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand)]
enum Command {
    /// Retarget animations from one GLB onto another
    Retarget(RetargetArguments),
    /// Classify the rig with a local model and cache the result
    Classify {
        file: PathBuf,
        /// Classify again even if the rig is already cached
        #[arg(long)]
        force: bool,
        /// Ollama model to classify with
        #[arg(long, env = "RIGOROUS_MODEL", default_value = classify::DEFAULT_MODEL)]
        model: String,
    },
    /// Show the skeleton, classification and clips of a GLB
    Info { file: PathBuf },
    /// Report where GLBs break the skeleton spec, exiting with 1 when any does
    Check {
        #[arg(required = true)]
        files: Vec<PathBuf>,
        /// Only bone names, sides and instance numbers
        #[arg(long)]
        naming: bool,
        /// Only the armature node and where the root bone sits
        #[arg(long)]
        hierarchy: bool,
        /// Only bone axes, the pelvis, scale and where the character stands
        #[arg(long)]
        orientation: bool,
    },
    /// Repair where a GLB breaks the skeleton spec, then report what is left
    Fix {
        file: PathBuf,
        /// Only rename bones
        #[arg(long)]
        naming: bool,
        /// Only drop helper bones and put the skeleton under its armature
        #[arg(long)]
        hierarchy: bool,
        /// Only bone axes, the pelvis, scale and where the character stands
        #[arg(long)]
        orientation: bool,
        /// Write the result here instead of updating the file
        #[arg(short, long)]
        output: Option<PathBuf>,
        /// Ollama model that classifies a rig no convention or cache covers
        #[arg(long, env = "RIGOROUS_MODEL", default_value = classify::DEFAULT_MODEL)]
        model: String,
    },
}

fn categories(naming: bool, hierarchy: bool, orientation: bool) -> Vec<Category> {
    [
        (naming, Category::Naming),
        (hierarchy, Category::Hierarchy),
        (orientation, Category::Orientation),
    ]
    .into_iter()
    .filter_map(|(wanted, category)| wanted.then_some(category))
    .collect()
}

#[derive(Args)]
struct RetargetArguments {
    /// GLB to take animations from
    source: PathBuf,
    /// GLB to retarget the animations onto
    destination: PathBuf,
    /// Reference pose clip, one name for both files or one per file, generated as a T-pose where missing [default: each file's bind pose]
    #[arg(long, num_args = 1..=2, value_names = ["SOURCE", "DESTINATION"])]
    pose: Vec<String>,
    /// Facing axis (+x, -x, +z or -z), one for both files or one per file
    #[arg(
        long,
        num_args = 1..=2,
        value_names = ["SOURCE", "DESTINATION"],
        default_value = "+z",
        allow_hyphen_values = true,
        value_parser = ["+x", "-x", "+z", "-z"],
    )]
    facing: Vec<String>,
    /// What happens to the animations the destination already has
    #[arg(long, value_enum, default_value_t)]
    mode: Mode,
    /// Write the result here instead of updating the destination
    #[arg(short, long)]
    output: Option<PathBuf>,
    /// Ollama model that classifies rigs without a cached classification
    #[arg(long, env = "RIGOROUS_MODEL", default_value = classify::DEFAULT_MODEL)]
    model: String,
}

fn retarget(arguments: RetargetArguments) -> anyhow::Result<()> {
    let options = commands::RetargetOptions {
        poses: &arguments.pose,
        facings: &arguments.facing,
        mode: arguments.mode,
        output: arguments.output.as_deref(),
        model: &arguments.model,
    };
    commands::retarget(&arguments.source, &arguments.destination, &options)
}

fn main() -> ExitCode {
    let result = match Cli::parse().command {
        Command::Retarget(arguments) => retarget(arguments).map(|()| true),
        Command::Classify { file, force, model } => {
            commands::classify(&file, force, &model).map(|()| true)
        }
        Command::Info { file } => commands::info(&file).map(|()| true),
        Command::Check {
            files,
            naming,
            hierarchy,
            orientation,
        } => commands::check(&files, &categories(naming, hierarchy, orientation)),
        Command::Fix {
            file,
            naming,
            hierarchy,
            orientation,
            output,
            model,
        } => commands::fix(
            &file,
            &commands::FixOptions {
                categories: &categories(naming, hierarchy, orientation),
                output: output.as_deref(),
                model: &model,
            },
        ),
    };
    match result {
        Ok(true) => ExitCode::SUCCESS,
        Ok(false) => ExitCode::FAILURE,
        Err(error) => {
            eprintln!("error: {error:#}");
            ExitCode::FAILURE
        }
    }
}
