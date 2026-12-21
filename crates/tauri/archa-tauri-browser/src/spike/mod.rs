//! The CDP spike harness: scripted scenarios that prove or disprove the six risks of the in-app browser design on a
//! live app (docs/blueprint/cdp-spike.md). Started by the desktop shell when `ARCHA_CDP_SPIKE` is set; writes
//! `report.json`, `report.md` and screenshots into the output directory, then exits the app.
//!
//! Not product code: it lives here so the scenarios can use the same transport and panel the product uses.

// Scenario scripts read top to bottom as test narratives; splitting them to satisfy pedantic size lints would hide the
// story, and nothing here ships in a release path.
#![allow(
    clippy::too_many_lines,
    clippy::many_single_char_names,
    clippy::cast_possible_truncation,
    clippy::cast_precision_loss,
    clippy::similar_names
)]

mod capture;
mod ctx;
pub mod fixtures;
mod report;
mod s1_plumbing;
mod s2_panel;
mod s3_profile;
mod s4_dpi;
mod s5_hidden;
mod s6_oopif;
mod util;

use std::path::PathBuf;

use tauri::{AppHandle, Runtime};

pub use report::{Outcome, Verdict};

/// What to run.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Phase {
    /// Scenarios 1, 2, 4, 5, 6 and the in-process part of 3.
    All,
    /// Scenario 3, first process: set a persistent and a session cookie, then exit.
    PersistSet,
    /// Scenario 3, second process (after a restart): are the cookies still there?
    PersistCheck,
}

impl Phase {
    #[must_use]
    pub fn parse(value: &str) -> Option<Self> {
        match value {
            "all" => Some(Self::All),
            "persist-set" => Some(Self::PersistSet),
            "persist-check" => Some(Self::PersistCheck),
            _ => None,
        }
    }
}

#[derive(Clone, Debug)]
pub struct SpikeConfig {
    pub out_dir: PathBuf,
    pub phase: Phase,
    /// The profile the product browser uses (the harness checks the real one).
    pub profile: crate::BrowserProfile,
}

/// Runs the scenarios on a worker thread (never the UI thread) and exits the app with 0 when all passed.
pub fn spawn<R: Runtime>(app: AppHandle<R>, config: SpikeConfig) {
    std::thread::spawn(move || {
        let outcomes = match ctx::Ctx::start(&app, &config) {
            Ok(ctx) => run(&ctx, config.phase),
            Err(e) => vec![Outcome::failed(0, "setup", e)],
        };
        let failed = report::write(&config.out_dir, config.phase, &outcomes);
        app.exit(i32::from(failed));
    });
}

fn run<R: Runtime>(ctx: &ctx::Ctx<R>, phase: Phase) -> Vec<Outcome> {
    match phase {
        Phase::All => vec![
            report::run(1, "CDP plumbing", ctx, s1_plumbing::run),
            report::run(2, "second webview, bounds, airspace", ctx, s2_panel::run),
            report::run(
                3,
                "separate profile (same process)",
                ctx,
                s3_profile::in_process,
            ),
            report::run(4, "DPI", ctx, s4_dpi::run),
            report::run(5, "screenshots while hidden", ctx, s5_hidden::run),
            report::run(6, "cross-origin iframes", ctx, s6_oopif::run),
        ],
        Phase::PersistSet => vec![report::run(
            3,
            "profile persistence: set",
            ctx,
            s3_profile::set,
        )],
        Phase::PersistCheck => {
            vec![report::run(
                3,
                "profile persistence: after restart",
                ctx,
                s3_profile::check,
            )]
        }
    }
}
