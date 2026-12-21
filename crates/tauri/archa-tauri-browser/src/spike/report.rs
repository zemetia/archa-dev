use std::fmt::Write as _;
use std::path::Path;

use serde::Serialize;

use super::Phase;
use super::ctx::Ctx;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
pub enum Verdict {
    Pass,
    PassWithWorkaround,
    Fail,
}

#[derive(Clone, Debug, Serialize)]
pub struct Outcome {
    pub id: u8,
    pub name: String,
    pub verdict: Verdict,
    pub evidence: Vec<String>,
}

impl Outcome {
    pub fn failed(id: u8, name: &str, why: impl Into<String>) -> Self {
        Self {
            id,
            name: name.to_owned(),
            verdict: Verdict::Fail,
            evidence: vec![format!("FAIL: {}", why.into())],
        }
    }
}

/// What a scenario fills in while it runs: every check is kept as a line of evidence.
#[derive(Default)]
pub struct Recorder {
    evidence: Vec<String>,
    failed: bool,
    workaround: bool,
}

impl Recorder {
    /// Records an assertion; a false one fails the scenario but lets it continue.
    pub fn check(&mut self, ok: bool, what: impl AsRef<str>) -> bool {
        let mark = if ok { "ok  " } else { "FAIL" };
        self.evidence.push(format!("{mark} {}", what.as_ref()));
        self.failed |= !ok;
        ok
    }

    /// A measurement or remark that is not a pass/fail.
    pub fn note(&mut self, what: impl AsRef<str>) {
        self.evidence.push(format!("note {}", what.as_ref()));
    }

    /// The scenario only passes because of a workaround (named in `what`).
    pub fn workaround(&mut self, what: impl AsRef<str>) {
        self.workaround = true;
        self.evidence.push(format!("work {}", what.as_ref()));
    }

    fn finish(self, id: u8, name: &str) -> Outcome {
        let verdict = if self.failed {
            Verdict::Fail
        } else if self.workaround {
            Verdict::PassWithWorkaround
        } else {
            Verdict::Pass
        };
        Outcome {
            id,
            name: name.to_owned(),
            verdict,
            evidence: self.evidence,
        }
    }
}

/// Runs one scenario; an `Err` becomes a failed check so a crash in one does not stop the others.
pub fn run<R: tauri::Runtime>(
    id: u8,
    name: &str,
    ctx: &Ctx<R>,
    scenario: fn(&Ctx<R>, &mut Recorder) -> Result<(), String>,
) -> Outcome {
    let mut rec = Recorder::default();
    if let Err(e) = scenario(ctx, &mut rec) {
        rec.check(false, format!("aborted: {e}"));
    }
    rec.finish(id, name)
}

/// Writes `report.json` and `report.md`. Returns whether any scenario failed.
pub fn write(out_dir: &Path, phase: Phase, outcomes: &[Outcome]) -> bool {
    let _ = std::fs::create_dir_all(out_dir);
    let tag = match phase {
        Phase::All => "all",
        Phase::PersistSet => "persist-set",
        Phase::PersistCheck => "persist-check",
    };
    let mut md = format!("# CDP spike report ({tag})\n\n");
    for o in outcomes {
        let _ = writeln!(md, "## {}. {}: {:?}\n", o.id, o.name, o.verdict);
        for line in &o.evidence {
            let _ = writeln!(md, "- {line}");
        }
        md.push('\n');
    }
    let json = serde_json::to_string_pretty(outcomes).unwrap_or_default();
    let _ = std::fs::write(out_dir.join(format!("report-{tag}.json")), json);
    let _ = std::fs::write(out_dir.join(format!("report-{tag}.md")), &md);
    println!("{md}");
    outcomes.iter().any(|o| o.verdict == Verdict::Fail)
}
