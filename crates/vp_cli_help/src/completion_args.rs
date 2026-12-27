//! Shared argument declarations for the launcher fallback and local CLI.
use clap::{Arg, Args, Command, arg};
use vp_shared::completion_metadata::CompletionProvider;
use vt_workspace::package_filter::PackageQueryArgs;

/// Parsed exec arguments (clap-derived).
#[derive(Debug, clap::Args)]
#[command(
    about = "Execute a command from local node_modules/.bin",
    after_help = "\
Examples:
  vp exec node --version                             # Run local node
  vp exec tsc --noEmit                               # Run local TypeScript compiler
  vp exec -c 'tsc --noEmit && prettier --check .'    # Shell mode
  vp exec -r -- tsc --noEmit                         # Run in all workspace packages
  vp exec --filter 'app...' -- tsc                   # Run in filtered packages"
)]
pub struct ExecArgs {
    #[clap(flatten)]
    pub packages: PackageQueryArgs,

    /// Execute the command within a shell environment
    #[clap(short = 'c', long = "shell-mode")]
    pub shell_mode: bool,

    /// Run concurrently without topological ordering
    #[clap(long)]
    pub parallel: bool,

    /// Reverse execution order
    #[clap(long)]
    pub reverse: bool,

    /// Resume from a specific package
    #[arg(long = "resume-from", add = CompletionProvider::Packages)]
    pub resume_from: Option<String>,

    /// Save results to vp-exec-summary.json
    #[clap(long = "report-summary")]
    pub report_summary: bool,

    /// Command and arguments to execute
    #[arg(trailing_var_arg = true, allow_hyphen_values = true)]
    pub command: Vec<String>,
}

pub fn annotate_package_query(cmd: Command) -> Command {
    cmd.mut_args(|arg| {
        if arg.get_long() == Some("filter") { arg.add(CompletionProvider::Packages) } else { arg }
    })
}

// Split the wrapper's trailing vector so only its first word gets a provider.
fn wrapper(cmd: Command, target: Arg) -> Command {
    let cmd = annotate_package_query(cmd);
    let original = cmd.get_positionals().next().map(|arg| arg.get_id().clone());
    let target = target.index(1);
    match original {
        Some(id) => cmd.mut_arg(id, |_| target),
        None => cmd.arg(target),
    }
    .arg(Arg::new("args").index(2).num_args(0..).trailing_var_arg(true).allow_hyphen_values(true))
}

pub fn annotate_run_command(cmd: Command) -> Command {
    wrapper(cmd, Arg::new("task").add(CompletionProvider::Tasks))
}

pub fn exec_completion_command() -> Command {
    wrapper(
        ExecArgs::augment_args(Command::new("exec")),
        Arg::new("bin").add(CompletionProvider::Bins),
    )
}

// The global CLI does not link Vite Task. The binding tests this subset against vt::Command.
pub fn run_fallback_command() -> Command {
    let cmd = PackageQueryArgs::augment_args(Command::new("run").about("Run tasks")).args([
        arg!(--parallel "Run concurrently without dependency ordering"),
        arg!(--"ignore-depends-on" "Skip task dependencies"),
        arg!(--"if-present" "Skip missing tasks"),
        arg!(--"no-bail" "Keep running after a failure"),
        arg!(--bail "Stop after a failure"),
        arg!(-v --verbose ... "Show a detailed summary"),
        arg!(--cache "Enable caching"),
        arg!(--"no-cache" "Disable caching"),
        arg!(--"remote-cache" <MODE> "Remote cache access").value_parser([
            "off",
            "read",
            "read-write",
        ]),
        arg!(--"concurrency-limit" <COUNT> "Maximum concurrent tasks"),
        arg!(--log <MODE> "Task output mode").value_parser(["interleaved", "labeled", "grouped"]),
        arg!(--"dry-run" "Show tasks without running them"),
        arg!(--"last-details" "Show the last run summary"),
        arg!(--json "Print JSON"),
    ]);
    annotate_run_command(cmd)
}
