use std::fmt::Write as _;

use serde::Serialize;

use crate::profile::{Report, ceiling};

pub const DEFAULT_TARGET: f64 = 1.3;

#[derive(Debug, Serialize, PartialEq, Eq, Clone, Copy)]
#[serde(rename_all = "kebab-case")]
pub enum Verdict {
    KeepTheOriginal,
    WorthACloserLook,
    OnlyALargerPort,
    NotEnoughEvidence,
}

impl Verdict {
    pub fn label(self) -> &'static str {
        match self {
            Verdict::KeepTheOriginal => "Keep the original",
            Verdict::WorthACloserLook => "Worth a closer look",
            Verdict::OnlyALargerPort => "Only a larger port could pay off",
            Verdict::NotEnoughEvidence => "Not enough evidence",
        }
    }
}

#[derive(Debug, Serialize)]
pub struct Candidate {
    pub name: String,
    pub file: String,
    pub line: u32,
    pub share: f64,
    pub ceiling: f64,
}

#[derive(Debug, Serialize)]
pub struct TokenEstimate {
    pub p10: u64,
    pub p50: u64,
    pub p90: u64,
    pub passed: u32,
    pub ports: u32,
    pub basis: &'static str,
}

pub const ROUGH_TOKENS: TokenEstimate = TokenEstimate {
    p10: 340_000,
    p50: 1_100_000,
    p90: 3_900_000,
    passed: 21,
    ports: 32,
    basis: "agent ports of one function from files of 53 to 122 non-blank lines, all languages pooled, \
            recorded 2026-12-18",
};

#[derive(Debug, Serialize)]
pub struct WorthIt {
    pub schema: &'static str,
    pub target: f64,
    pub verdict: Verdict,
    pub why: String,
    pub total_ms: f64,
    pub own_code_pct: f64,
    pub child_pct: f64,
    pub all_own_code_ceiling: Option<f64>,
    pub best: Option<Candidate>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub tokens: Option<&'static TokenEstimate>,
    pub next: String,
}

const PRO: &str = "Rust Anything Pro turns this measurement into a realistic speedup range, the \
                   token cost and pass rate of each plan, and which unit to port first, from \
                   recorded ports: https://rustanything.ai/pro";

pub fn assess(report: &Report, target: f64) -> WorthIt {
    let all = ceiling(report.repo_pct, None);
    let best = report
        .hot
        .iter()
        .filter(|h| {
            h.portable
                && h.exported
                && h.unit.is_some()
                && h.js_only.is_none()
                && !h.mostly_waits()
                && !in_command(&report.command, &h.file)
        })
        .filter_map(|h| {
            h.ceiling.map(|c| Candidate {
                name: h.name.clone(),
                file: h.file.clone(),
                line: h.line,
                share: h.total_pct,
                ceiling: c,
            })
        })
        .max_by(|a, b| a.ceiling.total_cmp(&b.ceiling));
    let own = report.repo_pct;
    let upper = match (all, best.as_ref().map(|b| b.ceiling)) {
        (Some(a), Some(b)) => Some(a.max(b)),
        (a, b) => a.or(b),
    };
    let (verdict, why, next) = if report.total_ms < crate::profile::MIN_RUN_MS {
        (
            Verdict::NotEnoughEvidence,
            format!(
                "The run took {:.0} ms, too short to say where the time goes.",
                report.total_ms
            ),
            "Run a longer, realistic workload and ask again.".to_string(),
        )
    } else if upper.is_none_or(|c| c < target) {
        let max = upper.unwrap_or(1.0);
        let mut why = format!(
            "This project's own code is {own:.0}% of the run. Even if all of it took no time at \
             all, the whole run would get at most {max:.2}x faster, below the {target:.2}x target."
        );
        if report.child_pct >= 20.0 {
            let _ = write!(
                why,
                " {:.0}% of the run waits on child processes.",
                report.child_pct
            );
        }
        (
            Verdict::KeepTheOriginal,
            why,
            if report.child_pct >= 20.0 {
                crate::profile::CHILD_ADVICE.to_string()
            } else {
                "Look at the runtime, libraries and I/O instead: they hold the rest of the run."
                    .to_string()
            },
        )
    } else if let Some(b) = best.as_ref().filter(|b| b.ceiling >= target) {
        (
            Verdict::WorthACloserLook,
            format!(
                "Porting {} ({}:{}) alone could make the whole run up to {:.2}x faster, at or \
                 above the {target:.2}x target. That is a ceiling: a real port lands below it.",
                b.name, b.file, b.line, b.ceiling
            ),
            PRO.to_string(),
        )
    } else {
        (
            Verdict::OnlyALargerPort,
            format!(
                "No single portable function reaches the {target:.2}x target, but the project's \
                 own code ({own:.0}% of the run) could reach up to {:.2}x if several of them \
                 moved together.",
                all.unwrap_or(1.0)
            ),
            PRO.to_string(),
        )
    };
    WorthIt {
        schema: "rust-anything/worth-it@1",
        target,
        verdict,
        why,
        total_ms: report.total_ms,
        own_code_pct: own,
        child_pct: report.child_pct,
        all_own_code_ceiling: all,
        tokens: matches!(
            verdict,
            Verdict::WorthACloserLook | Verdict::OnlyALargerPort
        )
        .then_some(&ROUGH_TOKENS),
        best,
        next,
    }
}

fn in_command(command: &[String], file: &str) -> bool {
    let file = file.replace('\\', "/");
    let file = file.trim_start_matches("./");
    command.iter().any(|arg| {
        let arg = arg.replace('\\', "/");
        let arg = arg.trim_start_matches("./");
        !arg.is_empty() && (file == arg || file.ends_with(&format!("/{arg}")))
    })
}

pub fn markdown(w: &WorthIt) -> String {
    let mut s = format!("# Is Rust worth it? {}\n\n{}\n\n", w.verdict.label(), w.why);
    let _ = writeln!(s, "- Run: {:.0} ms", w.total_ms);
    let _ = writeln!(
        s,
        "- Time in this project's own lines: {:.0}% of the run, not counting the library and built-in calls they make",
        w.own_code_pct
    );
    if w.child_pct > 0.0 {
        let _ = writeln!(s, "- Waiting on child processes: {:.0}%", w.child_pct);
    }
    if let Some(c) = w.all_own_code_ceiling {
        let _ = writeln!(s, "- Ceiling if those lines took no time: {c:.2}x");
    }
    if let Some(b) = &w.best {
        let _ = writeln!(
            s,
            "- Best single function: {} ({}:{}), {:.0}% of the run including the calls it makes, ceiling {:.2}x",
            b.name, b.file, b.line, b.share, b.ceiling
        );
    }
    if let Some(t) = w.tokens {
        let m = |x: u64| format!("{:.1}M", x as f64 / 1e6);
        let _ = writeln!(
            s,
            "- Rough agent cost per function: {} to {} tokens (middle {}); {} of {} recorded \
             ports passed ({})",
            m(t.p10),
            m(t.p90),
            m(t.p50),
            t.passed,
            t.ports,
            t.basis
        );
    }
    let _ = write!(s, "\nNext: {}\n", w.next);
    s
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::lang::Lang;
    use crate::profile::Hot;

    fn hot(name: &str, file: &str, pct: f64, exported: bool) -> Hot {
        Hot {
            name: name.into(),
            file: file.into(),
            line: 3,
            unit: Some(file.into()),
            exported,
            self_ms: 0.0,
            total_ms: 0.0,
            total_pct: pct,
            calls: None,
            ns_per_call: None,
            callers: Vec::new(),
            advice: String::new(),
            portable: true,
            js_only: None,
            params: Vec::new(),
            batch: None,
            child_pct: None,
            profile_separately: false,
            ceiling: ceiling(pct, None),
        }
    }

    fn report(total_ms: f64, repo_pct: f64, hot: Vec<Hot>) -> Report {
        Report {
            pprof: None,
            schema: "t",
            language: Lang::Python,
            command: vec!["python3".into(), "./bench.py".into()],
            total_ms,
            repo_pct,
            hot,
            compiled: Vec::new(),
            child_pct: 0.0,
            child_processes: Vec::new(),
            source_maps: Vec::new(),
        }
    }

    #[test]
    fn a_run_mostly_outside_the_projects_code_says_keep_the_original() {
        let w = assess(
            &report(900.0, 15.0, vec![hot("f", "lib.py", 10.0, true)]),
            1.3,
        );
        assert_eq!(w.verdict, Verdict::KeepTheOriginal);
        assert!(w.tokens.is_none());
        assert!(w.why.contains("at most 1.18x"), "{}", w.why);
    }

    #[test]
    fn one_hot_exported_function_past_the_target_is_worth_a_closer_look() {
        let w = assess(
            &report(
                900.0,
                80.0,
                vec![
                    hot("<module>", "bench.py", 98.0, false),
                    hot("main", "bench.py", 95.0, true),
                    hot("parse", "lib.py", 44.0, true),
                ],
            ),
            1.3,
        );
        assert_eq!(w.verdict, Verdict::WorthACloserLook);
        let best = w.best.as_ref().unwrap();
        assert_eq!((best.name.as_str(), best.ceiling), ("parse", 1.79));
        assert!(w.next.contains("rustanything.ai/pro"));
        assert!(markdown(&w).contains("0.3M to 3.9M tokens (middle 1.1M)"));
    }

    #[test]
    fn spread_out_time_needs_a_larger_port() {
        let w = assess(
            &report(900.0, 70.0, vec![hot("a", "lib.py", 12.0, true)]),
            1.3,
        );
        assert_eq!(w.verdict, Verdict::OnlyALargerPort);
    }

    #[test]
    fn a_function_calling_libraries_can_lift_the_ceiling_above_own_code() {
        let w = assess(
            &report(900.0, 10.0, vec![hot("load", "lib.py", 60.0, true)]),
            2.0,
        );
        assert_eq!(w.verdict, Verdict::WorthACloserLook);
    }

    #[test]
    fn a_short_run_is_not_enough_evidence() {
        let w = assess(
            &report(40.0, 90.0, vec![hot("f", "lib.py", 80.0, true)]),
            1.3,
        );
        assert_eq!(w.verdict, Verdict::NotEnoughEvidence);
        assert!(markdown(&w).starts_with("# Is Rust worth it? Not enough evidence"));
    }

    #[test]
    fn in_command_matches_dot_slash_files() {
        assert!(in_command(&["python3".into(), "./bench.py".into()], "./bench.py"));
        assert!(in_command(&["python3".into(), "bench.py".into()], "./bench.py"));
        assert!(!in_command(&["python3".into(), "bench.py".into()], "./lib.py"));
    }
}
