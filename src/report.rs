use serde_json::Value;

use crate::ci::{CiJob, CiStatus};
use crate::discord::{COLOR_PENDING, COLOR_RUNNING, COLOR_SUCCESS, container, separator, text};
use crate::ticket::Ticket;

const WHITE: &str = "\x1b[38;2;255;255;255m";
const YELLOW: &str = "\x1b[38;2;254;231;92m";
const GREEN: &str = "\x1b[38;2;87;242;135m";
const RED: &str = "\x1b[38;2;237;66;69m";
const RESET: &str = "\x1b[0m";

pub fn initial_report(project_name: &str, has_design: bool, has_ci: bool) -> Value {
    let mut components = vec![
        text(&format!("## {project_name}")),
        text("⚪ Initializing verification"),
    ];

    if has_design {
        components.push(separator());

        components.push(text(
            "**Implementation**\n\
             ⚪ Waiting for implementation",
        ));
    }

    if has_ci {
        components.push(separator());

        components.push(text(
            "**Final CI**\n\
             ⚪ Pending",
        ));
    }

    components.push(separator());

    components.push(text("-# Local Verify initialized."));

    container(COLOR_PENDING, components)
}

pub fn watching_report(
    project_name: &str,
    feature_name: &str,
    tickets: &[Ticket],
    has_ci: bool,
) -> Value {
    let total = tickets.len();

    let completed = tickets
        .iter()
        .filter(|ticket| ticket.is_completed())
        .count();

    let all_completed = total > 0 && completed == total;

    let (status, color) = if all_completed && has_ci {
        ("🟡 Tickets completed — CI pending", COLOR_RUNNING)
    } else if all_completed {
        ("🟢 All tickets completed", COLOR_SUCCESS)
    } else {
        ("🟡 Implementation in progress", COLOR_RUNNING)
    };

    let mut components = vec![
        text(&format!("## {feature_name}\n-# {project_name}")),
        text(status),
        text(&progress_bar(completed, total)),
        text(&format!("-# {completed}/{total} tickets completed")),
        separator(),
        text("**Implementation**"),
    ];

    if tickets.is_empty() {
        components.push(text("⚪ No tickets found"));
    } else {
        let max_width = tickets
            .iter()
            .map(|ticket| ticket.name.chars().count())
            .max()
            .unwrap_or(0);

        let rows = tickets
            .iter()
            .map(|ticket| {
                let (icon, color) = if ticket.is_completed() {
                    ("✅", GREEN)
                } else if ticket.checked > 0 {
                    ("🟡", YELLOW)
                } else {
                    ("⚪", WHITE)
                };

                let count = format!("{}/{}", ticket.checked, ticket.total);

                format!(
                    "{icon} {:<width$}    {color}{:>5}{RESET}",
                    ticket.name,
                    count,
                    width = max_width,
                )
            })
            .collect::<Vec<_>>()
            .join("\n");

        components.push(text(&format!("```ansi\n{rows}\n```")));
    }

    if has_ci {
        components.push(separator());
        components.push(text("**Final CI**"));

        // TODO: Discover actual jobs from the CI configuration.
        let jobs = vec![
            CiJob::new("Build"),
            CiJob::new("Lint"),
            CiJob::new("Unit tests"),
            CiJob::new("Integration tests"),
        ];

        components.push(ci_report(&jobs));
    }

    components.push(separator());

    let footer = if all_completed && has_ci {
        "-# Waiting for final CI verification."
    } else if all_completed {
        "-# Ticket monitoring completed."
    } else {
        "-# Watching feature directory for changes."
    };

    components.push(text(footer));

    container(color, components)
}

fn progress_bar(completed: usize, total: usize) -> String {
    const WIDTH: usize = 10;

    let filled = if total == 0 {
        0
    } else {
        (completed * WIDTH / total).min(WIDTH)
    };

    let empty = WIDTH - filled;

    format!("{}{}", "🟩".repeat(filled), "⬛".repeat(empty),)
}

fn ci_report(jobs: &[CiJob]) -> Value {
    if jobs.is_empty() {
        return text("⚪ No CI jobs found");
    }

    let max_width = jobs
        .iter()
        .map(|job| job.name.chars().count())
        .max()
        .unwrap_or(0);

    let rows = jobs
        .iter()
        .map(|job| {
            let (icon, color, status) = match job.status {
                CiStatus::Pending => ("⚪", WHITE, "Pending"),
                CiStatus::Running => ("🟡", YELLOW, "Running"),
                CiStatus::Passed => ("✅", GREEN, "Passed"),
                CiStatus::Error => ("❌", RED, "Error"),
            };

            format!(
                "{icon} {:<width$}    {color}{:>7}{RESET}",
                job.name,
                status,
                width = max_width,
            )
        })
        .collect::<Vec<_>>()
        .join("\n");

    text(&format!("```ansi\n{rows}\n```"))
}

pub fn stopped_report(previous: &Value) -> Value {
    let mut payload = previous.clone();

    if let Some(container) = payload
        .get_mut("components")
        .and_then(Value::as_array_mut)
        .and_then(|components| components.first_mut())
    {
        container["accent_color"] = serde_json::json!(COLOR_PENDING);

        if let Some(components) = container
            .get_mut("components")
            .and_then(Value::as_array_mut)
        {
            // Update overall status.
            if let Some(status) = components.get_mut(1) {
                *status = text("⚪ Monitoring stopped");
            }

            // Update footer.
            if let Some(footer) = components.last_mut() {
                *footer = text("-# Monitoring stopped by user.");
            }
        }
    }

    payload
}
