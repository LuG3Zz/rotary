use clap::{Args, Parser, Subcommand};
use std::path::PathBuf;

#[derive(Debug, Clone, Parser)]
#[command(
    name = "rotary",
    version,
    about = "Config-driven radial launcher for scripts, commands, apps and URLs"
)]
pub struct Cli {
    /// Override the config file path
    #[arg(long, global = true, value_name = "FILE")]
    pub config: Option<PathBuf>,

    /// Run hidden in the background and wait for `rotary open`
    #[arg(long)]
    pub daemon: bool,

    #[command(subcommand)]
    pub command: Option<Command>,
}

#[derive(Debug, Clone, Subcommand)]
pub enum Command {
    /// Show the wheel (forwards to an already-running instance when possible)
    Open(OpenArgs),
    /// Parse and validate the config, reporting every error
    Check,
    /// Print pages, items and actions
    List,
    /// Execute one item's action directly, without showing the UI
    Run(RunArgs),
}

#[derive(Debug, Clone, Args, Default)]
pub struct OpenArgs {
    /// Start directly in the item ring of this page
    #[arg(long, value_name = "PAGE_ID")]
    pub page: Option<String>,

    /// Keep the wheel open: disables the inactivity timeout (Esc/selection still closes it)
    #[arg(long)]
    pub hold: bool,

    /// Disable open and page-switch animations
    #[arg(long)]
    pub no_anim: bool,

    /// Dry-run mode: log selections but do not execute actions
    #[arg(long)]
    pub test: bool,

    /// Do not forward to a running instance; start a separate standalone window
    #[arg(long)]
    pub no_daemon: bool,
}

#[derive(Debug, Clone, Args)]
pub struct RunArgs {
    /// Globally unique item id
    pub item_id: String,
}

/// The subset of an `open` invocation that can be forwarded to a running instance.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct OpenRequest {
    pub page: Option<String>,
    pub hold: bool,
    pub no_anim: bool,
    pub dry_run: bool,
    pub config: Option<PathBuf>,
}

impl OpenRequest {
    pub fn from_open_args(args: &OpenArgs, config: Option<PathBuf>) -> Self {
        Self {
            page: args.page.clone(),
            hold: args.hold,
            no_anim: args.no_anim,
            dry_run: args.test,
            config,
        }
    }

    pub fn dry_run_request() -> Self {
        Self {
            dry_run: false,
            ..Self::default()
        }
    }
}

/// Parse the argv of a second process. Returns None for anything that is not an `open`.
pub fn parse_forward_request(argv: &[String]) -> Option<OpenRequest> {
    let cli = Cli::try_parse_from(argv).ok()?;
    if cli.daemon {
        return None;
    }
    match cli.command {
        Some(Command::Open(args)) if !args.no_daemon => {
            Some(OpenRequest::from_open_args(&args, cli.config))
        }
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn argv(args: &[&str]) -> Vec<String> {
        std::iter::once("rotary".to_string())
            .chain(args.iter().map(|s| s.to_string()))
            .collect()
    }

    #[test]
    fn parses_open_request_flags() {
        let cli = Cli::try_parse_from(argv(&[
            "--config",
            "/tmp/x.toml",
            "open",
            "--page",
            "tools",
            "--hold",
            "--no-anim",
            "--test",
        ]))
        .unwrap();
        assert_eq!(cli.config.as_deref(), Some(std::path::Path::new("/tmp/x.toml")));
        match cli.command.unwrap() {
            Command::Open(args) => {
                assert_eq!(args.page.as_deref(), Some("tools"));
                assert!(args.hold && args.no_anim && args.test && !args.no_daemon);
            }
            _ => panic!("expected open"),
        }
    }

    #[test]
    fn forwards_only_regular_open() {
        let req = parse_forward_request(&argv(&["open", "--page", "tools"])).unwrap();
        assert_eq!(req.page.as_deref(), Some("tools"));
        assert!(!req.dry_run);

        assert!(parse_forward_request(&argv(&["open", "--no-daemon"])).is_none());
        assert!(parse_forward_request(&argv(&["check"])).is_none());
        assert!(parse_forward_request(&argv(&["--daemon"])).is_none());
        assert!(parse_forward_request(&argv(&["run", "x"])).is_none());
    }

    #[test]
    fn parses_global_config_after_subcommand() {
        let cli = Cli::try_parse_from(argv(&["check", "--config", "a.toml"])).unwrap();
        assert_eq!(cli.config.as_deref(), Some(std::path::Path::new("a.toml")));
        assert!(matches!(cli.command, Some(Command::Check)));
    }
}

