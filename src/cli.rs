//! Global CLI Setup.

use std::env;
use std::io;

use clap::{CommandFactory, Parser, Subcommand, ValueEnum};
use clap_complete::Shell;
use const_format::{concatcp, formatcp};
use tracing_subscriber::EnvFilter;
use tracing_subscriber::filter::LevelFilter;

use crate::{
    command::{self, apply::DeployOpts},
    error::{ColmenaError, ColmenaResult},
    nix::{Hive, HivePath, NixFlags},
    progress::spinner::{self, SpinnerStyle},
};

/// Base URL of the manual, without the trailing slash.
const MANUAL_URL_BASE: &str = "https://colmena.cli.rs";

/// URL to the manual.
///
/// We maintain CLI and Nix API stability for each minor version.
/// This ensures that the user always sees accurate documentations, and we can
/// easily perform updates to the manual after a release.
const MANUAL_URL: &str = concatcp!(
    MANUAL_URL_BASE,
    "/",
    env!("CARGO_PKG_VERSION_MAJOR"),
    ".",
    env!("CARGO_PKG_VERSION_MINOR")
);

/// The note shown when the user is using a pre-release version.
///
/// API stability cannot be guaranteed for pre-release versions.
/// Links to the version currently in development automatically
/// leads the user to the unstable manual.
const MANUAL_DISCREPANCY_NOTE: &str = "\nNote: You are using a pre-release version of Colmena, so the supported options may be different from what's in the manual.";

static LONG_ABOUT: &str = formatcp!(
    r#"NixOS deployment tool

Colmena helps you deploy to multiple hosts running NixOS.
For more details, read the manual at <{}>.

{}"#,
    MANUAL_URL,
    if !env!("CARGO_PKG_VERSION_PRE").is_empty() {
        MANUAL_DISCREPANCY_NOTE
    } else {
        ""
    }
);

static CONFIG_HELP: &str = formatcp!(
    r#"If this argument is not specified, Colmena will search upwards from the current working directory for a file named "flake.nix" or "hive.nix". This behavior is disabled if --config/-f is given explicitly.

For a sample configuration, check the manual at <{}>.
"#,
    MANUAL_URL
);

/// Display order in `--help` for arguments that should be shown first.
///
/// Currently reserved for -f/--config.
const HELP_ORDER_FIRST: usize = 100;

/// Display order in `--help` for arguments that are not very important.
const HELP_ORDER_LOW: usize = 2000;

/// When to display color.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, ValueEnum)]
enum ColorWhen {
    /// Detect automatically.
    #[default]
    Auto,

    /// Always display colors.
    Always,

    /// Never display colors.
    Never,
}

impl std::fmt::Display for ColorWhen {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            Self::Auto => "auto",
            Self::Always => "always",
            Self::Never => "never",
        })
    }
}

/// NixOS deployment tool
#[derive(Parser)]
#[command(
    name = "Colmena",
    bin_name = "colmena",
    author = "Zhaofeng Li <hello@zhaofeng.li>",
    version = env!("CARGO_PKG_VERSION"),
    long_about = LONG_ABOUT,
    max_term_width = 100,
)]
struct Opts {
    /// Path to a Hive expression, a flake.nix, or a Nix Flake URI
    #[arg(
        short = 'f',
        long,
        value_name = "CONFIG",
        long_help = CONFIG_HELP,
        display_order = HELP_ORDER_FIRST,
        global = true,
    )]
    config: Option<String>,

    /// Show debug information for Nix commands
    ///
    /// Passes --show-trace to Nix commands
    #[arg(long, global = true)]
    show_trace: bool,

    /// Allow impure expressions
    ///
    /// Passes --impure to Nix commands
    #[arg(long, global = true)]
    impure: bool,

    /// Passes an arbitrary option to Nix commands
    ///
    /// Applies to every Nix invocation Colmena makes, on this machine and on
    /// deployment targets. A value naming a local path, such as
    /// extra-builtins-file, is passed to the targets unchanged, where the
    /// path may not exist.
    #[arg(
        long,
        global = true,
        num_args = 2,
        value_names = ["NAME", "VALUE"],
    )]
    nix_option: Vec<String>,

    /// When to colorize the output
    ///
    /// By default, Colmena enables colorized output when the terminal supports it.
    ///
    /// It's also possible to specify the preference using environment variables. See
    /// <https://bixense.com/clicolors>.
    #[arg(
        long,
        value_name = "WHEN",
        default_value_t,
        global = true,
        display_order = HELP_ORDER_LOW,
    )]
    color: ColorWhen,

    /// Style of the progress spinner
    #[arg(
        long,
        value_name = "STYLE",
        value_enum,
        default_value_t,
        global = true,
        display_order = HELP_ORDER_LOW,
    )]
    spinner: SpinnerStyle,

    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand)]
enum Command {
    Apply(command::apply::Opts),

    #[cfg(target_os = "linux")]
    ApplyLocal(command::apply_local::Opts),

    /// Build configurations but not push to remote machines
    ///
    /// This subcommand behaves as if you invoked `apply` with the `build` goal.
    Build {
        #[command(flatten)]
        deploy: DeployOpts,
    },

    Eval(command::eval::Opts),

    /// Upload keys to remote hosts
    ///
    /// This subcommand behaves as if you invoked `apply` with the pseudo `keys` goal.
    UploadKeys {
        #[command(flatten)]
        deploy: DeployOpts,
    },

    Exec(command::exec::Opts),

    /// Start an interactive REPL with the complete configuration
    ///
    /// In the REPL, you can inspect the configuration interactively with tab
    /// completion. The node configurations are accessible under the `nodes`
    /// attribute set.
    Repl,

    /// Show information about the current Nix installation
    NixInfo,

    /// Run progress spinner tests
    #[cfg(debug_assertions)]
    #[command(hide = true)]
    TestProgress,

    /// Generate shell auto-completion files (Internal)
    #[command(hide = true)]
    GenCompletions {
        shell: Shell,
    },
}

/// Builds the Nix flags from the CLI options.
fn get_nix_flags(opts: &Opts) -> NixFlags {
    let mut flags = NixFlags::default();
    flags.set_show_trace(opts.show_trace);
    flags.set_impure(opts.impure);

    for [name, value] in opts.nix_option.as_chunks::<2>().0 {
        flags.add_option(name.clone(), value.clone());
    }

    flags
}

async fn get_hive(opts: &Opts, flags: NixFlags) -> ColmenaResult<Hive> {
    let path = match &opts.config {
        Some(config) => HivePath::resolve(config, &flags).await?,
        None => {
            // traverse upwards until we find hive.nix
            let mut cur = std::env::current_dir()?;
            let mut file_path = None;

            loop {
                let flake = cur.join("flake.nix");
                if flake.is_file() {
                    file_path = Some(flake);
                    break;
                }

                let legacy = cur.join("hive.nix");
                if legacy.is_file() {
                    file_path = Some(legacy);
                    break;
                }

                match cur.parent() {
                    Some(parent) => {
                        cur = parent.to_owned();
                    }
                    None => {
                        break;
                    }
                }
            }

            let Some(file_path) = file_path else {
                return Err(ColmenaError::NoHiveFound {
                    dir: std::env::current_dir()?,
                });
            };

            HivePath::from_path(file_path, &flags).await?
        }
    };

    match &path {
        HivePath::Legacy(p) => {
            tracing::info!("Using configuration: {}", p.to_string_lossy());
        }
        HivePath::Flake(flake) => {
            tracing::info!("Using flake: {}", flake.uri());
        }
    }

    Hive::new(path, flags)
}

pub async fn run() {
    let opts = Opts::parse();

    set_color_pref(&opts.color);
    spinner::set_style(opts.spinner);
    init_logging();

    if let Command::GenCompletions { shell } = opts.command {
        print_completions(shell, &mut Opts::command());
        return;
    }

    let flags = get_nix_flags(&opts);

    use crate::troubleshooter::run_wrapped as r;

    // nix-info does not read the hive
    if let Command::NixInfo = opts.command {
        r(command::nix_info::run(flags)).await;
        return;
    }

    let hive = match get_hive(&opts, flags).await {
        Ok(hive) => hive,
        Err(error) => {
            tracing::error!("Failed to load the hive: {}", error);
            quit::with_code(2);
        }
    };

    match opts.command {
        Command::Apply(args) => r(command::apply::run(hive, args)).await,
        #[cfg(target_os = "linux")]
        Command::ApplyLocal(args) => r(command::apply_local::run(hive, args)).await,
        Command::Eval(args) => r(command::eval::run(hive, args)).await,
        Command::Exec(args) => r(command::exec::run(hive, args)).await,
        Command::Repl => r(command::repl::run(hive)).await,
        #[cfg(debug_assertions)]
        Command::TestProgress => r(command::test_progress::run()).await,
        Command::Build { deploy } => {
            let args = command::apply::Opts {
                deploy,
                goal: crate::nix::Goal::Build,
            };
            r(command::apply::run(hive, args)).await
        }
        Command::UploadKeys { deploy } => {
            let args = command::apply::Opts {
                deploy,
                goal: crate::nix::Goal::UploadKeys,
            };
            r(command::apply::run(hive, args)).await
        }
        Command::NixInfo | Command::GenCompletions { .. } => unreachable!(),
    }
}

fn print_completions(shell: Shell, cmd: &mut clap::Command) {
    let bin_name = cmd
        .get_bin_name()
        .expect("Must have a bin_name")
        .to_string();

    clap_complete::generate(shell, cmd, bin_name.clone(), &mut std::io::stdout());

    if shell == Shell::Fish {
        print!("{}", fish_completions(cmd, &bin_name));
    }
}

/// Fish completions that clap_complete does not generate.
///
/// Its fish generator does not complete positional arguments, so this adds
/// their possible values, such as the goals of `apply`. It also completes
/// `--on` with the names of the hive's nodes, evaluated when completing.
fn fish_completions(cmd: &clap::Command, bin_name: &str) -> String {
    use std::fmt::Write;

    let escape = |s: &str| s.replace('\\', "\\\\").replace('\'', "\\'");
    // As clap_complete names its helper functions.
    let fn_name = bin_name.replace('-', "_");
    let mut out = String::new();
    let mut with_on = Vec::new();

    for sub in cmd.get_subcommands().filter(|sub| !sub.is_hide_set()) {
        let condition = format!("__fish_{fn_name}_using_subcommand {}", sub.get_name());

        for arg in sub.get_positionals() {
            for value in arg.get_possible_values() {
                if value.is_hide_set() {
                    continue;
                }
                let help = value.get_help().map(|h| h.to_string()).unwrap_or_default();
                writeln!(
                    out,
                    "complete -c {bin_name} -n \"{condition}\" -f -a '{}' -d '{}'",
                    escape(value.get_name()),
                    escape(&help),
                )
                .unwrap();
            }
        }

        if sub.get_arguments().any(|arg| arg.get_long() == Some("on")) {
            with_on.push(condition);
        }
    }

    if !with_on.is_empty() {
        writeln!(
            out,
            r#"
function __fish_{fn_name}_nodes --description 'Print the names of the nodes in the hive'
    set -l args
    set -l config_next 0
    for token in (commandline -opc)[2..]
        if test $config_next = 1
            set -a args --config $token
            set config_next 0
        else if contains -- $token -f --config
            set config_next 1
        else if string match -q -- '--config=*' $token
            set -a args $token
        end
    end
    command {bin_name} $args eval -E '{{ nodes, ... }}: builtins.attrNames nodes' 2>/dev/null | string match -rag '"([^"]+)"'
end

complete -c {bin_name} -n "{}" -l on -x -a "(__fish_append , (__fish_{fn_name}_nodes))""#,
            with_on.join("; or "),
        )
        .unwrap();
    }

    out
}

fn set_color_pref(when: &ColorWhen) {
    if when != &ColorWhen::Auto {
        console::set_colors_enabled(when == &ColorWhen::Always);
        console::set_colors_enabled_stderr(when == &ColorWhen::Always);
    }
}

fn init_logging() {
    let colors_enabled = console::colors_enabled_stderr();
    let filter = EnvFilter::builder()
        .with_default_directive(LevelFilter::INFO.into())
        .from_env_lossy();
    tracing_subscriber::fmt()
        .with_target(false)
        .with_level(true)
        .with_writer(io::stderr)
        .with_env_filter(filter)
        .without_time()
        .with_ansi(colors_enabled)
        .init();
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_fish_completions() {
        let mut cmd = Opts::command();
        cmd.build();
        let fish = fish_completions(&cmd, "colmena");

        // Goals, which the generated fish completions lack as a positional argument
        assert!(fish.contains(
            "complete -c colmena -n \"__fish_colmena_using_subcommand apply\" -f -a 'dry-activate'"
        ));

        // Node names for --on, for each subcommand that takes it
        assert!(fish.contains("function __fish_colmena_nodes"));
        let on = fish
            .lines()
            .find(|line| line.contains(" -l on "))
            .expect("--on is completed");
        for sub in ["apply", "build", "exec", "upload-keys"] {
            assert!(on.contains(&format!("__fish_colmena_using_subcommand {sub}")));
        }
        assert!(on.ends_with("-x -a \"(__fish_append , (__fish_colmena_nodes))\""));

        // Nothing for hidden subcommands
        assert!(!fish.contains("gen-completions"));
    }
}
