//! Critique layer: turn trajectory telemetry into structured findings.
//!
//! Reuses the `FIND n PASS|BUG` vocabulary from `playtest.rs` so output is
//! drop-in comparable to the #43 fan-out harness. Findings reason over the
//! whole match, not a single frame — this is the "advanced critic".

use serde::Serialize;

use crate::runner::MatchReport;

/// Severity of a finding.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub enum Severity {
    Bug,
    Note,
}

/// A single structured finding.
#[derive(Debug, Clone, Serialize)]
pub struct Finding {
    pub id: &'static str,
    pub severity: Severity,
    pub msg: String,
}

/// Thresholds (tunable). AI/mob that acts on less than this fraction of its
/// turns is considered passive.
const ACTION_RATE_FLOOR: f64 = 0.5;

/// Produce findings for one match report.
pub fn critique(report: &MatchReport, turn_cap: u32) -> Vec<Finding> {
    let mut out = Vec::new();

    // FIND 1: mob / AI passivity.
    if report.ai_commands > 0 && report.action_rate() < ACTION_RATE_FLOOR {
        out.push(Finding {
            id: "mob-passivity",
            severity: Severity::Bug,
            msg: format!(
                "AI/mob action rate {:.2} < {:.2} (accepted {}/{} commands)",
                report.action_rate(),
                ACTION_RATE_FLOOR,
                report.ai_accepted,
                report.ai_commands
            ),
        });
    } else if report.ai_commands > 0 {
        out.push(Finding {
            id: "mob-passivity",
            severity: Severity::Note,
            msg: format!("AI/mob action rate {:.2} OK", report.action_rate()),
        });
    }

    // FIND 2: no win path (cap hit, no winner).
    if report.no_winner(turn_cap) {
        out.push(Finding {
            id: "no-win-path",
            severity: Severity::Bug,
            msg: format!(
                "match hit turn cap {} with no winner (tick={})",
                turn_cap, report.final_tick
            ),
        });
    }

    // FIND 3: rejection storm (agent commands frequently denied -> likely a
    // policy/server mismatch worth a human look).
    if report.ai_commands > 4 && report.ai_denied as f64 / report.ai_commands as f64 > 0.5 {
        out.push(Finding {
            id: "rejection-storm",
            severity: Severity::Note,
            msg: format!(
                "{}/{} agent commands rejected — policy may be issuing illegal moves",
                report.ai_denied, report.ai_commands
            ),
        });
    }

    out
}

/// Render findings in the `FIND n PASS|BUG: <evidence>` vocabulary so the
/// output is comparable to `playtest.rs`.
pub fn render_findings(findings: &[Finding]) -> String {
    let mut s = String::new();
    for (i, f) in findings.iter().enumerate() {
        let tag = match f.severity {
            Severity::Bug => "BUG",
            Severity::Note => "PASS",
        };
        s.push_str(&format!("FIND {} {}: {} — {}\n", i + 1, tag, f.id, f.msg));
    }
    if findings.is_empty() {
        s.push_str("FIND 1 PASS: no findings\n");
    }
    s
}
