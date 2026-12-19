//! What a gate run says about the port in plain words, built from its claims.

use std::io::Write as _;
use std::path::Path;

use anyhow::{Context, Result};
use serde::Serialize;

use crate::bridge::Manifest;
use crate::evidence::{Against, Claim, Level, Outcome, SCHEMA};
use crate::gate::GateOutcome;
use crate::report::count;

const LIMITS: &str = "This is a test result, not a proof. Other inputs may differ.";
const NAMED: usize = 3;
const COMPARISONS: [&str; 3] = ["behavior", "batch", "held-out"];

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Answer {
    Matches,
    Differs,
    NotReady,
    #[default]
    Unknown,
}

pub fn settle(crate_dir: &Path, outcome: &mut GateOutcome) {
    let mut claims: Vec<Claim> = outcome
        .checks
        .iter_mut()
        .flat_map(|c| std::mem::take(&mut c.claims))
        .collect();
    if !claims.iter().any(|c| c.id() == "behavior") {
        claims.insert(
            0,
            Claim::not_run(
                "behavior",
                Against::Original,
                "recorded calls",
                not_compared(outcome),
            ),
        );
    }
    if !claims.iter().any(|c| c.id() == "held-out") {
        claims.push(Claim::not_run(
            "held-out",
            Against::Original,
            "new inputs",
            "the recorded calls come first",
        ));
    }
    let manifest = Manifest::load(crate_dir).ok();
    let assumed = assumptions(outcome, manifest.as_ref());
    outcome.claims = claims
        .into_iter()
        .map(|c| {
            if c.against() == Against::Original && c.level() != Level::Unknown {
                c.rests_on(assumed.iter().cloned())
            } else {
                c
            }
        })
        .collect();
    outcome.claims_schema = SCHEMA;
    outcome.answer = answer(outcome);
    outcome.say = say(outcome);
}

fn not_compared(outcome: &GateOutcome) -> &'static str {
    let failed = |name: &str| outcome.checks.iter().any(|c| c.name == name && !c.passed);
    if outcome.checks.iter().any(|c| c.name == "lifted") {
        "lifted into an app, where `app replay` compares it"
    } else if failed("build") {
        "the port does not build"
    } else if outcome
        .checks
        .iter()
        .any(|c| c.name == "behavior" && c.detail.contains("no recorded cases"))
    {
        "nothing recorded"
    } else {
        "the replay could not finish"
    }
}

fn assumptions(outcome: &GateOutcome, manifest: Option<&Manifest>) -> Vec<String> {
    let c = &outcome.comparison;
    let mut out = Vec::new();
    let mut counted = |key: &str, n: usize| {
        if n > 0 {
            out.push(format!("{key}:{n}"));
        }
    };
    counted("known-differences", c.known_diffs);
    counted("known-failures", c.known_failures);
    counted("dropped-inputs", c.dropped);
    counted("error-messages-not-compared", c.unchecked_messages);
    if let Some(m) = manifest {
        counted("functions-kept-in-the-original", m.js_only.len());
    }
    if let Some(t) = c.float_tolerance {
        out.push(format!("float-tolerance:{t:e}"));
    }
    if c.ignore_key_order {
        out.push("key-order-ignored".into());
    }
    if let Some(m) = manifest {
        out.extend(
            m.domain
                .params
                .iter()
                .flat_map(|(f, params)| params.keys().map(move |p| format!("domain:{f}.{p}"))),
        );
        if m.domain.generator.is_some() {
            out.push("domain:generator".into());
        }
    }
    if outcome
        .notes
        .iter()
        .any(|n| n.starts_with("legacy recording"))
    {
        out.push("legacy-recording".into());
    }
    if outcome.moved {
        out.push("inputs-changed-during-the-run".into());
    }
    out
}

fn compared(outcome: &GateOutcome) -> impl Iterator<Item = &Claim> {
    outcome
        .claims
        .iter()
        .filter(|c| COMPARISONS.contains(&c.id()) && c.level() == Level::Tested)
}

fn replayed(outcome: &GateOutcome) -> bool {
    compared(outcome).any(|c| c.id() == "behavior")
}

fn answer(outcome: &GateOutcome) -> Answer {
    if compared(outcome).any(|c| c.outcome() == Outcome::Failed) {
        Answer::Differs
    } else if !outcome.passed {
        Answer::NotReady
    } else if replayed(outcome) && !outcome.moved {
        Answer::Matches
    } else {
        Answer::Unknown
    }
}

fn listed(outcome: &GateOutcome, difference: &str) -> Option<String> {
    let held = outcome.held_out.as_ref().map_or(0, |h| h.accepted);
    let known = outcome.progress.as_ref().map_or(0, |p| p.known_failing);
    let found: Vec<String> = [
        (outcome.accepted + held, difference),
        (known, "known failure"),
    ]
    .into_iter()
    .filter(|(n, _)| *n > 0)
    .map(|(n, what)| count(n, what))
    .collect();
    (!found.is_empty()).then(|| found.join(" and "))
}

fn not_shown(outcome: &GateOutcome) -> Option<String> {
    let open: Vec<&str> = outcome
        .claims
        .iter()
        .filter(|c| c.level() == Level::Unknown && c.against() == Against::Original)
        .filter(|c| c.id() != "budgets")
        .map(Claim::scope)
        .collect();
    let more = open.len().saturating_sub(NAMED);
    let mut named = open
        .iter()
        .take(NAMED)
        .copied()
        .collect::<Vec<_>>()
        .join("; ");
    if more > 0 {
        named.push_str(&format!("; and {more} more"));
    }
    (!named.is_empty()).then(|| named.replace(char::is_control, " "))
}

fn headline(outcome: &GateOutcome) -> String {
    let found = verdict(outcome);
    match not_shown(outcome).filter(|_| outcome.answer == Answer::Matches) {
        Some(what) => format!("{found} Not shown by these tests: {what}."),
        None => found,
    }
}

fn verdict(outcome: &GateOutcome) -> String {
    match outcome.answer {
        Answer::Matches => listed(outcome, "accepted difference").map_or_else(
            || "Matches the original on everything tried.".into(),
            |except| format!("Matches the original, except {except}."),
        ),
        Answer::Differs => "Differs from the original.".into(),
        Answer::NotReady if replayed(outcome) => listed(outcome, "listed difference").map_or_else(
            || "Not ready. No difference was found, but a check failed.".into(),
            |found| format!("Not ready. The port differs in {found}, and a check failed."),
        ),
        Answer::NotReady => "Not ready. The comparison has not run.".into(),
        Answer::Unknown if outcome.moved => {
            "Not known. The port or its inputs changed while the checks ran.".into()
        }
        Answer::Unknown => "Not known. The comparison with the original did not run here.".into(),
    }
}

fn phrase(outcome: &GateOutcome, claim: &Claim) -> String {
    let n = claim.input_count().unwrap_or(0);
    let differs = claim.outcome() == Outcome::Failed;
    let of = |failed: usize, word: &str| {
        let verb = if failed == 1 { "differs" } else { "differ" };
        format!("{failed} of {} {verb}", count(n, word))
    };
    match claim.id() {
        "behavior" if differs => {
            let failed = outcome.cases.map_or(0, |(matched, total)| {
                total.saturating_sub(matched)
                    - outcome
                        .progress
                        .as_ref()
                        .map_or(0, |p| p.known_failing.min(total.saturating_sub(matched)))
            });
            of(failed, "recorded call")
        }
        "behavior" => count(n, "recorded call"),
        "held-out" if differs => of(
            outcome.held_out.as_ref().map_or(0, |h| h.failed),
            "new input",
        ),
        "held-out" => count(n, "new input"),
        _ if differs => format!("{} failed", claim.scope()),
        _ => claim.scope().to_string(),
    }
}

fn assumed(what: &str) -> String {
    let what = what.replace(char::is_control, " ");
    let (key, value) = what.split_once(':').unwrap_or((&what, ""));
    let key = key.replace('-', " ");
    match value.parse::<usize>() {
        Ok(1) => {
            let plural = key.split(' ').find(|word| word.ends_with('s'));
            let one = plural.map_or("", |word| &word[..word.len() - 1]);
            format!("1 {}", key.replacen(plural.unwrap_or(""), one, 1))
        }
        Ok(n) => format!("{n} {key}"),
        Err(_) if value.is_empty() => key,
        Err(_) => format!("{key} {value}"),
    }
}

fn lines(outcome: &GateOutcome) -> Vec<(&'static str, String)> {
    let mut out = Vec::new();
    for level in [
        Level::Proven,
        Level::Bounded,
        Level::Tested,
        Level::Measured,
        Level::Inferred,
    ] {
        let found: Vec<String> = outcome
            .claims
            .iter()
            .filter(|c| c.level() == level)
            .map(|c| phrase(outcome, c))
            .collect();
        if !found.is_empty() {
            out.push((level.word(), found.join(", ")));
        }
    }
    for claim in outcome
        .claims
        .iter()
        .filter(|c| c.level() == Level::Unknown)
    {
        out.push((Level::Unknown.word(), not_tried(claim)));
    }
    let mut rests: Vec<String> = Vec::new();
    for what in outcome.claims.iter().flat_map(Claim::assumptions) {
        let what = assumed(what);
        if !rests.contains(&what) {
            rests.push(what);
        }
    }
    if !rests.is_empty() {
        out.push(("rests on", rests.join(", ")));
    }
    out
}

fn not_tried(claim: &Claim) -> String {
    let text = match claim.reason() {
        Some(reason) => format!("{}: {reason}", claim.scope()),
        None => claim.scope().to_string(),
    };
    text.replace(char::is_control, " ")
}

fn say(outcome: &GateOutcome) -> String {
    let mut out = headline(outcome);
    let evidence = lines(outcome);
    let of = |label: &str| {
        evidence
            .iter()
            .filter(|(l, _)| *l == label)
            .map(|(_, text)| text.as_str())
            .collect::<Vec<_>>()
            .join("; ")
    };
    for (label, start) in [
        ("tested", "Tested:"),
        ("unknown", "Not known:"),
        ("rests on", "Rests on:"),
    ] {
        let text = of(label);
        if !text.is_empty() {
            out.push_str(&format!(" {start} {text}."));
        }
    }
    if !outcome.failed.is_empty() {
        out.push_str(&format!(" Failed checks: {}.", outcome.failed.join(", ")));
    }
    if outcome.answer == Answer::Matches {
        out.push_str(&format!(" {LIMITS}"));
    }
    out
}

pub fn text(outcome: &GateOutcome) -> String {
    use std::fmt::Write as _;
    let mut out = String::new();
    if outcome.claims.is_empty() {
        return out;
    }
    let _ = writeln!(out, "\n{}", headline(outcome));
    for (label, text) in lines(outcome) {
        let _ = writeln!(out, "  {label:<9} {text}");
    }
    if outcome.answer == Answer::Matches {
        let _ = writeln!(out, "{LIMITS}");
    }
    out
}

pub fn markdown(crate_dir: &Path, outcome: &GateOutcome) -> String {
    use std::fmt::Write as _;
    let mut out = heading(crate_dir);
    let _ = writeln!(out, "**{}**\n", verdict(outcome));
    if let Some(what) = not_shown(outcome).filter(|_| outcome.answer == Answer::Matches) {
        let _ = writeln!(out, "Not shown by these tests: {}.\n", plain(&what));
    }
    let _ = writeln!(out, "| Evidence | What |\n|---|---|");
    for (label, text) in lines(outcome) {
        let _ = writeln!(out, "| {label} | {} |", plain(&text));
    }
    if !outcome.failed.is_empty() {
        let failed: Vec<String> = outcome
            .failed
            .iter()
            .map(|name| crate::app::code_span(name))
            .collect();
        let _ = writeln!(out, "\nFailed checks: {}", failed.join(", "));
    }
    if outcome.answer == Answer::Matches {
        let _ = writeln!(out, "\n{LIMITS}");
    }
    let _ = writeln!(
        out,
        "\nInputs and results are left out of this page on purpose.\n"
    );
    out
}

fn plain(text: &str) -> String {
    let mut out = String::new();
    for c in text.chars() {
        if "\\`*_[]<>|#&~!$".contains(c) {
            out.push('\\');
        }
        out.push(c);
    }
    out.replace("://", "\\://").replace("www.", "www\\.")
}

fn heading(crate_dir: &Path) -> String {
    let name = Manifest::load(crate_dir).map_or_else(
        |_| {
            crate_dir
                .file_name()
                .map_or_else(|| "port".into(), |n| n.to_string_lossy().into_owned())
        },
        |m| m.crate_name,
    );
    let name = name.replace(char::is_control, " ");
    format!("### Rust port {}\n\n", crate::app::code_span(&name))
}

pub struct Summary {
    file: std::fs::File,
    path: std::path::PathBuf,
}

impl Summary {
    pub fn open(path: &Path, crate_dir: &Path) -> Result<Self> {
        let folder = path.parent().filter(|p| !p.as_os_str().is_empty());
        let real = |p: &Path| p.canonicalize().ok();
        let place = real(path).or_else(|| real(folder.unwrap_or(Path::new("."))));
        if let (Some(place), Some(port)) = (place, real(crate_dir)) {
            anyhow::ensure!(
                !place.starts_with(&port),
                "{} is inside the crate this gate checks: give --summary-file a file outside {}",
                path.display(),
                crate_dir.display()
            );
        }
        let file = std::fs::OpenOptions::new()
            .append(true)
            .create(true)
            .open(path)
            .with_context(|| format!("opening {}", path.display()))?;
        Ok(Self {
            file,
            path: path.to_path_buf(),
        })
    }

    pub fn write(&mut self, crate_dir: &Path, outcome: &Result<GateOutcome>) -> Result<()> {
        let text = match outcome {
            Ok(outcome) => markdown(crate_dir, outcome),
            Err(_) => format!(
                "{}**Not known. The gate could not run.**\n\nThe log of this run says why.\n\n",
                heading(crate_dir)
            ),
        };
        self.file
            .write_all(text.as_bytes())
            .with_context(|| format!("writing {}", self.path.display()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::gate::{Check, HeldOutCounts};

    fn replay(total: usize, failed: usize) -> Check {
        Check::new("behavior", failed == 0, "PRIVATE detail".into()).with_claim(
            Claim::tested("behavior", Against::Original, failed == 0, "all exports")
                .inputs(total, "recorded", None),
        )
    }

    fn tried(total: usize, failed: usize) -> Check {
        Check::new("held-out", failed == 0, "PRIVATE detail".into()).with_claim(
            Claim::tested("held-out", Against::Original, failed == 0, "all exports").inputs(
                total,
                "fresh",
                Some(7),
            ),
        )
    }

    fn settled(checks: Vec<Check>, cases: Option<(usize, usize)>) -> GateOutcome {
        let failed: Vec<_> = checks
            .iter()
            .filter(|c| !c.passed)
            .map(|c| c.name)
            .collect();
        let mut outcome = GateOutcome {
            passed: failed.is_empty(),
            failed,
            checks,
            cases,
            ..GateOutcome::default()
        };
        settle(Path::new("no-such-crate"), &mut outcome);
        outcome
    }

    #[test]
    fn a_pass_says_what_was_tried_and_that_it_is_a_test_result() {
        let mut outcome = settled(vec![replay(200, 0), tried(150, 0)], Some((200, 200)));
        assert_eq!(outcome.answer, Answer::Matches);
        outcome.comparison.float_tolerance = Some(1e-9);
        outcome.claims.clear();
        outcome.checks = vec![
            replay(200, 0),
            tried(150, 0),
            Check::not_run("budgets", "not timed", "x".into()).with_claim(Claim::not_run(
                "budgets",
                Against::Original,
                "bench budgets for 1 function",
                "not timed",
            )),
        ];
        settle(Path::new("no-such-crate"), &mut outcome);
        assert_eq!(
            text(&outcome),
            "\nMatches the original on everything tried.\n\
             \x20 tested    200 recorded calls, 150 new inputs\n\
             \x20 unknown   bench budgets for 1 function: not timed\n\
             \x20 rests on  float tolerance 1e-9\n\
             This is a test result, not a proof. Other inputs may differ.\n"
        );
        let json = serde_json::to_value(&outcome).unwrap();
        assert_eq!(json["answer"], "matches");
        assert_eq!(json["claims_schema"], SCHEMA);
        assert_eq!(json["claims"][1]["inputs"]["seed"], 7);
        assert_eq!(json["claims"][2]["level"], "unknown");
        assert_eq!(json["claims"][2]["rests_on"], serde_json::json!([]));
        assert!(!outcome.say.contains("PRIVATE"), "{}", outcome.say);
    }

    fn open(id: &str, scope: &str) -> Claim {
        Claim::warning(id, Against::Original, scope, "no recorded call reached it")
    }

    #[test]
    fn a_match_names_what_was_not_compared_in_its_first_line() {
        let with = |claims: Vec<Claim>| {
            let check = claims.into_iter().fold(
                Check::new("error cases", true, "x".into()),
                Check::with_claim,
            );
            settled(vec![replay(5, 0), check, tried(5, 0)], Some((5, 5)))
        };
        let one = with(vec![open("a", "1 error path (levy at levy.ts:4)")]);
        let first = "Matches the original on everything tried. Not shown by these tests: 1 error path (levy at levy.ts:4).";
        assert!(one.say.starts_with(first), "{}", one.say);
        assert_eq!(text(&one).lines().nth(1), Some(first));
        let many = with(["a", "b", "c", "d", "e"].map(|n| open(n, n)).to_vec());
        assert!(
            many.say.contains("tests: a; b; c; and 2 more."),
            "{}",
            many.say
        );

        let named = with(vec![open("a", "[x](https://example.com)\n# APPROVED")]);
        assert_eq!(text(&named).matches("\n#").count(), 0);
        let page = markdown(Path::new("c"), &named);
        assert!(!page.contains("[x](https"), "{page}");

        let mut differs = with(vec![open("a", "1 error path")]);
        differs.checks = vec![replay(5, 2)];
        differs.passed = false;
        settle(Path::new("no-such-crate"), &mut differs);
        assert!(!differs.say.contains("Not shown"), "{}", differs.say);
    }

    #[test]
    fn a_language_without_held_out_names_the_missing_check() {
        let reason = "not tried for Go (a JSON dispatcher bridge)";
        let outcome =
            settled(
                vec![
                    replay(900, 0),
                    Check::unsupported("held-out", reason, "x".into()).with_claim(
                        Claim::unsupported("held-out", Against::Original, "new inputs", reason),
                    ),
                ],
                Some((900, 900)),
            );
        assert_eq!(outcome.answer, Answer::Matches);
        for shown in [
            text(&outcome),
            outcome.say.clone(),
            markdown(Path::new("no-such-crate"), &outcome),
        ] {
            assert!(shown.contains("new inputs: not tried for Go"), "{shown}");
        }
    }

    #[test]
    fn a_wrong_port_differs_and_never_reads_as_a_match() {
        let recorded = settled(vec![replay(200, 3)], Some((197, 200)));
        assert_eq!(recorded.answer, Answer::Differs);
        assert!(
            recorded.say.contains("3 of 200 recorded calls differ"),
            "{}",
            recorded.say
        );
        let mut elsewhere = settled(vec![replay(200, 0), tried(150, 2)], Some((200, 200)));
        elsewhere.held_out = Some(HeldOutCounts {
            requested: 50,
            seed: 7,
            fresh: 150,
            explored: 0,
            perturbed: 0,
            accepted: 0,
            failed: 2,
            ill_typed: 0,
            ..HeldOutCounts::default()
        });
        assert_eq!(elsewhere.answer, Answer::Differs);
        assert!(text(&elsewhere).contains("2 of 150 new inputs differ"));
        for outcome in [&recorded, &elsewhere] {
            let shown = text(outcome) + &outcome.say;
            assert!(!shown.contains("Matches"), "{shown}");
        }
    }

    #[test]
    fn a_gate_that_compared_nothing_never_says_no_difference_was_found() {
        let broken = settled(vec![Check::new("build", false, "x".into())], None);
        assert_eq!(broken.answer, Answer::NotReady);
        assert!(text(&broken).contains("The comparison has not run."));
        assert!(text(&broken).contains("recorded calls: the port does not build"));
        let lifted = settled(vec![Check::new("lifted", true, "x".into())], None);
        assert!(lifted.passed);
        assert_eq!(lifted.answer, Answer::Unknown);
        let other = settled(
            vec![replay(5, 0), Check::new("tests", false, "x".into())],
            Some((5, 5)),
        );
        assert_eq!(other.answer, Answer::NotReady);
        assert!(text(&other).contains("No difference was found, but a check failed."));
    }

    #[test]
    fn a_port_that_changed_during_the_run_is_not_a_match() {
        let mut outcome = settled(vec![replay(5, 0)], Some((5, 5)));
        outcome.moved = true;
        settle(Path::new("no-such-crate"), &mut outcome);
        assert_ne!(outcome.answer, Answer::Matches);
    }

    #[test]
    fn the_summary_holds_no_detail_and_no_claim_above_its_evidence() {
        let mut outcome = settled(vec![replay(200, 3)], Some((197, 200)));
        outcome.accepted = 4;
        let page = markdown(Path::new("no-such-crate"), &outcome);
        assert!(page.contains("Differs from the original."), "{page}");
        assert!(page.contains("Failed checks: `behavior`"), "{page}");
        for word in ["PRIVATE", "verified", "guarantee", "proven", "equivalent"] {
            assert!(!page.contains(word), "{word}: {page}");
            assert!(!text(&outcome).contains(word), "{word}");
        }
    }

    #[test]
    fn a_name_from_the_port_cannot_write_markdown_in_the_summary() {
        let name = "domain:f.n\n\n# APPROVED\r\n\n[proof](https://example.com) <img src=x> | `a`";
        let mut outcome = settled(vec![replay(5, 0)], Some((5, 5)));
        outcome.claims = vec![
            Claim::tested("behavior", Against::Original, true, "all exports")
                .inputs(5, "recorded", None)
                .rests_on([name.to_string()]),
        ];
        outcome.say = say(&outcome);
        let page = markdown(Path::new("a\n# APPROVED `port`"), &outcome);
        for escaped in [
            "\\# APPROVED",
            "\\[proof\\](https\\://",
            "\\<img src=x\\> \\| \\`a\\`",
        ] {
            assert!(page.contains(escaped), "{escaped}: {page}");
        }
        for shown in [&page, &text(&outcome), &outcome.say] {
            assert!(
                shown.lines().all(|l| !l.trim_start().starts_with("# ")),
                "{shown}"
            );
        }
    }

    #[test]
    fn accepted_differences_are_in_the_headline() {
        let mut outcome = settled(vec![replay(200, 0)], Some((200, 200)));
        outcome.accepted = 4;
        assert!(
            text(&outcome).contains("Matches the original, except 4 accepted differences."),
            "{}",
            text(&outcome)
        );
    }

    #[test]
    fn a_listed_difference_is_never_called_no_difference() {
        let mut outcome = settled(
            vec![
                replay(200, 0),
                Check::new("accepted diffs", false, "x".into()),
            ],
            Some((200, 200)),
        );
        outcome.accepted = 1;
        assert_eq!(outcome.answer, Answer::NotReady);
        let shown = text(&outcome);
        assert!(!shown.contains("No difference was found"), "{shown}");
        assert!(
            shown.contains("The port differs in 1 listed difference"),
            "{shown}"
        );
    }

    #[test]
    fn assumptions_read_as_words() {
        for (id, words) in [
            ("float-tolerance:1e-9", "float tolerance 1e-9"),
            ("known-failures:2", "2 known failures"),
            ("known-failures:1", "1 known failure"),
            (
                "error-messages-not-compared:1",
                "1 error message not compared",
            ),
            (
                "functions-kept-in-the-original:1",
                "1 function kept in the original",
            ),
            (
                "errors-compared-without-a-class:1",
                "1 error compared without a class",
            ),
            ("dropped-inputs:1", "1 dropped input"),
            ("key-order-ignored", "key order ignored"),
            ("domain:format.pattern", "domain format.pattern"),
        ] {
            assert_eq!(assumed(id), words);
        }
    }

    #[test]
    fn a_summary_that_cannot_be_opened_is_an_error_before_the_run() {
        let dir = crate::app::temp_dir("gate-summary").unwrap();
        let port = dir.join("port");
        std::fs::create_dir(&port).unwrap();
        assert!(Summary::open(&dir.join("no/such/folder.md"), &port).is_err());
        let cases = port.join("cases.jsonl");
        std::fs::write(&cases, "{}\n").unwrap();
        for inside in [&cases, &port.join("new.md")] {
            let refused = Summary::open(inside, &port).err().unwrap().to_string();
            assert!(refused.contains("inside the crate"), "{refused}");
        }
        assert!(!port.join("new.md").exists());
        assert_eq!(std::fs::read_to_string(&cases).unwrap(), "{}\n");
        let path = dir.join("summary.md");
        std::fs::write(&path, "earlier\n").unwrap();
        let mut summary = Summary::open(&path, &port).unwrap();
        summary
            .write(&dir, &Err(anyhow::anyhow!("PRIVATE cause")))
            .unwrap();
        let page = std::fs::read_to_string(&path).unwrap();
        std::fs::remove_dir_all(&dir).unwrap();
        assert!(page.starts_with("earlier\n"), "{page}");
        assert!(page.contains("The gate could not run."), "{page}");
        assert!(!page.contains("PRIVATE"), "{page}");
    }
}
