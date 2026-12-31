pub mod action;
pub mod app;
pub mod cli;
pub mod config;
pub mod logger;
pub mod platform;

use crate::cli::{Cli, Command, OpenRequest};
use crate::config::ConfigErrors;
use clap::{CommandFactory, Parser};
use std::path::Path;

pub fn entry() {
    logger::init();
    let cli = Cli::parse();
    let config_path = config::resolve_config_path(cli.config.as_deref());

    #[cfg(target_os = "linux")]
    {
        let starts_gui = cli.daemon || matches!(cli.command, Some(Command::Open(_)));
        // On WebKitGTK 2.54.x the DMA-BUF renderer mis-composites a
        // transparent window (the background shows stale desktop content).
        // Falling back to the SHM path fixes transparency for this small
        // static UI. Applies to daemon and standalone GUI processes alike;
        // an explicit user value wins.
        if starts_gui && std::env::var_os("WEBKIT_DISABLE_DMABUF_RENDERER").is_none() {
            std::env::set_var("WEBKIT_DISABLE_DMABUF_RENDERER", "1");
        }
    }

    if cli.daemon {
        if cli.command.is_some() {
            eprintln!("error: --daemon must be used on its own (or as `rotary --daemon`)");
            std::process::exit(2);
        }
        if let Err(error) = app::run(app::RunMode::Daemon, config_path, None, true) {
            log_error!("daemon exited with an error: {error:#}");
            std::process::exit(1);
        }
        return;
    }

    match cli.command {
        None => {
            let mut command = Cli::command();
            let _ = command.print_help();
            println!();
        }
        Some(Command::Check) => match check_text(&config_path) {
            Ok(text) => print!("{text}"),
            Err(errors) => {
                eprint!("{errors}");
                std::process::exit(1);
            }
        },
        Some(Command::List) => match list_text(&config_path) {
            Ok(text) => print!("{text}"),
            Err(errors) => {
                eprint!("{errors}");
                std::process::exit(1);
            }
        },
        Some(Command::Run(args)) => match run_item(&config_path, &args.item_id) {
            Ok(text) => println!("{text}"),
            Err(error) => {
                eprintln!("error: {error}");
                std::process::exit(1);
            }
        },
        Some(Command::Open(args)) => {
            let request = OpenRequest::from_open_args(&args, cli.config.clone());
            let enable_single_instance = !args.no_daemon;
            if let Err(error) = app::run(
                app::RunMode::Standalone,
                config_path,
                Some(request),
                enable_single_instance,
            ) {
                log_error!("rotary open exited with an error: {error:#}");
                std::process::exit(1);
            }
        }
    }
}

pub fn check_text(path: &Path) -> Result<String, ConfigErrors> {
    let config = config::load(path)?;
    let items: usize = config.pages.iter().map(|page| page.items.len()).sum();
    Ok(format!(
        "OK {}: {} page(s), {} item(s)\n",
        path.display(),
        config.pages.len(),
        items
    ))
}

pub fn list_text(path: &Path) -> Result<String, ConfigErrors> {
    let config = config::load(path)?;
    Ok(config.list_text())
}

pub fn run_item(path: &Path, item_id: &str) -> Result<String, String> {
    let config = config::load(path).map_err(|errors| errors.to_string())?;
    let (_page, item) = config
        .find_item(item_id)
        .ok_or_else(|| format!("item '{item_id}' was not found in {}", path.display()))?;
    action::execute_action(&item.action, &config.config_dir)?;
    Ok(format!("action started: {}", item.action.summary()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use std::time::Duration;

    fn write_config(dir: &Path, body: &str) -> std::path::PathBuf {
        let path = dir.join("config.toml");
        fs::write(&path, body).unwrap();
        path
    }

    #[test]
    fn check_reports_ok_counts() {
        let dir = tempfile::tempdir().unwrap();
        let path = write_config(
            dir.path(),
            r#"
[[page]]
id = "a"
label = "A"
  [[page.item]]
  id = "one"
  label = "One"
  run = "true"
  [[page.item]]
  id = "two"
  label = "Two"
  url = "https://example.com"
"#,
        );
        let text = check_text(&path).unwrap();
        assert!(text.starts_with("OK "));
        assert!(text.contains("1 page(s), 2 item(s)"));
    }

    #[test]
    fn check_reports_errors_with_line_number() {
        let dir = tempfile::tempdir().unwrap();
        let path = write_config(dir.path(), "[[page]]\nid = \"a\"\nlabel = \n");
        let errors = check_text(&path).unwrap_err();
        let text = errors.to_string();
        assert!(text.contains("line 3"), "{text}");
        assert!(text.contains(&path.display().to_string()));
    }

    #[test]
    fn list_formats_pages_and_actions() {
        let dir = tempfile::tempdir().unwrap();
        let path = write_config(
            dir.path(),
            r#"
[[page]]
id = "tools"
label = "工具"
icon = "🧰"
  [[page.item]]
  id = "shot"
  label = "截图"
  icon = "📸"
  run = "grim"
"#,
        );
        let text = list_text(&path).unwrap();
        assert!(text.contains("page\ttools\t工具\t🧰"));
        assert!(text.contains("item\tshot\t截图\t📸\trun: grim"));
    }

    #[test]
    fn run_item_executes_without_ui() {
        let dir = tempfile::tempdir().unwrap();
        let marker = dir.path().join("ran.txt");
        let path = write_config(
            dir.path(),
            &format!(
                "[[page]]\nid = \"a\"\nlabel = \"A\"\n  [[page.item]]\n  id = \"touch\"\n  label = \"Touch\"\n  run = \"printf ok > {}\"\n",
                marker.display()
            ),
        );
        let text = run_item(&path, "touch").unwrap();
        assert!(text.contains("run: printf ok"));
        for _ in 0..100 {
            if marker.exists() {
                break;
            }
            std::thread::sleep(Duration::from_millis(20));
        }
        assert_eq!(fs::read_to_string(&marker).unwrap(), "ok");
    }

    #[test]
    fn run_item_reports_unknown_item() {
        let dir = tempfile::tempdir().unwrap();
        let path = write_config(
            dir.path(),
            "[[page]]\nid = \"a\"\nlabel = \"A\"\n  [[page.item]]\n  id = \"one\"\n  label = \"One\"\n  run = \"true\"\n",
        );
        let error = run_item(&path, "missing").unwrap_err();
        assert!(error.contains("was not found"));
    }
}
