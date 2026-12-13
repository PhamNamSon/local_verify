mod ci;
mod discord;
mod feature;
mod process;
mod report;
mod ticket;
mod watcher;

use anyhow::{Context, Result, bail};
use clap::Parser;
use discord::Discord;
use process::Worker;
use watcher::Watcher;

use std::path::{Path, PathBuf};
use std::time::Duration;

const POLL_INTERVAL: Duration = Duration::from_secs(5);

#[derive(Parser, Debug)]
#[command(
    name = "lv",
    version,
    about = "Local development progress tracking and verification"
)]
struct Cli {
    #[arg(default_value = ".")]
    path: PathBuf,
    pid: Option<u32>,
    #[arg(long, hide = true)]
    worker: bool,
}

fn main() -> Result<()> {
    let cli = Cli::parse();

    if !cli.worker {
        match cli.path.to_str() {
            Some("status") => {
                return process::status();
            }

            Some("stop") => {
                let pid = cli.pid.context("Usage: lv stop <PID>")?;

                return process::stop(pid);
            }

            _ => {}
        }
    }

    if cli.pid.is_some() {
        bail!("PID is only supported with lv stop");
    }

    // Validate project path.
    let project_path = cli
        .path
        .canonicalize()
        .with_context(|| format!("Invalid project path: {}", cli.path.display()))?;

    if !project_path.is_dir() {
        bail!("Project path must be a directory");
    }

    let has_design = project_path.join(".design").is_dir();

    let has_ci = project_path.join(".gitlab-ci.yml").is_file()
        || project_path.join(".github/workflows").is_dir();

    // Nothing to monitor.
    if !has_design && !has_ci {
        return Ok(());
    }

    // Validate feature structure before starting.
    let feature_path = if has_design {
        Some(feature::latest_feature(&project_path)?)
    } else {
        None
    };

    // Start the detached worker.
    if !cli.worker {
        return process::start(&project_path);
    }

    // Acquire exclusive worker ownership.
    let worker = Worker::new(&project_path)?;

    run_worker(&project_path, feature_path, has_ci, &worker)
}

fn run_worker(
    project_path: &Path,
    feature_path: Option<PathBuf>,
    has_ci: bool,
    worker: &Worker,
) -> Result<()> {
    let project_name = project_path
        .file_name()
        .and_then(|name| name.to_str())
        .unwrap_or("Unknown project");

    // Load Local Verify's private environment.
    let config_path = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join(".env");

    if config_path.is_file() {
        dotenvy::from_path(&config_path)?;
    }

    let webhook_url =
        std::env::var("DISCORD_WEBHOOK_URL").context("DISCORD_WEBHOOK_URL is not configured")?;

    let discord = Discord::new(webhook_url)?;

    if let Some(feature_path) = feature_path {
        let feature_name = feature_path
            .file_name()
            .and_then(|name| name.to_str())
            .unwrap_or("Unknown feature")
            .to_owned();

        let watcher = Watcher::new(feature_path);

        let mut tickets = watcher.snapshot()?.tickets();

        let mut previous_report =
            report::watching_report(project_name, &feature_name, &tickets, has_ci);

        let message_id = discord.send(&previous_report)?;

        // Notify the parent that startup succeeded.
        worker.ready()?;

        loop {
            // Graceful shutdown.
            if worker.should_stop() {
                let payload = report::stopped_report(&previous_report);

                discord.edit(&message_id, &payload)?;

                break;
            }

            // Check whether implementation is completed.
            let all_completed =
                !tickets.is_empty() && tickets.iter().all(|ticket| ticket.is_completed());

            if all_completed {
                // TODO: Specification completion gate.
                // TODO: Execute final CI.

                break;
            }

            worker.sleep(POLL_INTERVAL);

            if worker.should_stop() {
                continue;
            }

            let snapshot = match watcher.snapshot() {
                Ok(snapshot) => snapshot,
                Err(_) => continue,
            };

            let current_tickets = snapshot.tickets();

            let payload =
                report::watching_report(project_name, &feature_name, &current_tickets, has_ci);

            if payload != previous_report {
                if discord.edit(&message_id, &payload).is_err() {
                    continue;
                }

                previous_report = payload;
            }

            tickets = current_tickets;
        }
    } else if has_ci {
        let payload = report::initial_report(project_name, false, true);

        let _message_id = discord.send(&payload)?;

        worker.ready()?;

        // TODO: Execute final CI.
    }

    Ok(())
}
