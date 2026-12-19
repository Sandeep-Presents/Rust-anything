use std::collections::BTreeSet;
use std::path::{Component, Path, PathBuf};

use serde::Serialize;

const NOT_FOUND: [&str; 5] = [
    "no such file",
    "enoent",
    "cannot find the file",
    "cannot find the path",
    "failed to open stream",
];

const SHOWN: usize = 5;

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct FreshMissing {
    pub cases: Vec<String>,
    pub paths: Vec<String>,
    pub fresh: Vec<String>,
}

pub(crate) struct Failed<'a> {
    pub(crate) name: &'a str,
    pub(crate) error: &'a str,
    pub(crate) held: Vec<&'a Path>,
}

pub(crate) fn find<'a>(
    repo: &Path,
    run: &[String],
    failed: impl IntoIterator<Item = Failed<'a>>,
) -> Option<FreshMissing> {
    let mut cases = Vec::new();
    let mut paths = BTreeSet::new();
    for case in failed {
        let named: Vec<String> = named_paths(case.error, run)
            .into_iter()
            .filter(|path| repo.join(path).exists())
            .filter(|path| !case.held.iter().any(|held| held.starts_with(path)))
            .collect();
        if !named.is_empty() {
            cases.push(case.name.to_string());
            paths.extend(named);
        }
    }
    if cases.is_empty() {
        return None;
    }
    let fresh: BTreeSet<String> = paths
        .iter()
        .filter_map(|path| path.split('/').next())
        .map(str::to_string)
        .collect();
    Some(FreshMissing {
        cases,
        paths: paths.into_iter().collect(),
        fresh: fresh.into_iter().collect(),
    })
}

fn named_paths(error: &str, run: &[String]) -> BTreeSet<String> {
    let mut own: BTreeSet<String> = program(run)
        .iter()
        .filter_map(|word| Path::new(word).file_name()?.to_str())
        .map(str::to_string)
        .collect();
    let (usage, lines): (Vec<&str>, Vec<&str>) = error
        .lines()
        .partition(|line| line.trim_start().to_lowercase().starts_with("usage"));
    own.extend(
        usage
            .iter()
            .flat_map(|line| words(line))
            .map(str::to_string),
    );
    let mut found = BTreeSet::new();
    for line in lines {
        let lower = line.to_lowercase();
        let not_found = NOT_FOUND.iter().any(|phrase| lower.contains(phrase));
        for word in quoted(line).into_iter().chain(words(line)) {
            if let Some(path) = as_path(word)
                && (not_found || path.contains('/') || path.contains('.'))
                && !own.contains(path.as_str())
            {
                found.insert(path);
            }
        }
    }
    found
}

fn program(run: &[String]) -> &[String] {
    let script = run
        .iter()
        .skip(1)
        .position(|word| !word.starts_with('-'))
        .map_or(run.len(), |at| at + 2);
    &run[..script]
}

fn quoted(line: &str) -> Vec<&str> {
    let mut out = Vec::new();
    let mut rest = line;
    while let Some(at) = rest.find(['\'', '"', '`']) {
        let quote = rest[at..].chars().next().unwrap_or('"');
        let Some(end) = rest[at + 1..].find(quote) else {
            rest = &rest[at + 1..];
            continue;
        };
        let inner = &rest[at + 1..at + 1 + end];
        if inner.contains(' ')
            && (inner.contains('/') || inner.contains('\\') || inner.contains('.'))
        {
            out.push(inner);
        }
        rest = &rest[at + 1..];
    }
    out
}

fn words(line: &str) -> impl Iterator<Item = &str> {
    line.split(|c: char| c.is_whitespace() || "\"'`(){}<>,;=|".contains(c))
        .filter(|word| !word.is_empty())
}

fn as_path(word: &str) -> Option<String> {
    let word = word.replace('\\', "/");
    if word.starts_with("[REPO]") {
        return None;
    }
    let word = word
        .strip_prefix("[CWD]/")
        .unwrap_or(&word)
        .trim_start_matches('[')
        .trim_end_matches([':', '.', '!', '?', ']', '/']);
    let source_place = word
        .split_once(':')
        .is_some_and(|(_, rest)| rest.starts_with(|c: char| c.is_ascii_digit()));
    if source_place {
        return None;
    }
    let path = Path::new(word);
    let parts: Option<PathBuf> = path
        .components()
        .filter(|part| *part != Component::CurDir)
        .map(|part| matches!(part, Component::Normal(_)).then_some(part))
        .collect();
    let parts = parts.filter(|path| path.file_name().is_some())?;
    Some(parts.to_str()?.replace('\\', "/"))
}

pub fn warning(missing: &FreshMissing) -> String {
    let more = missing.paths.len().saturating_sub(SHOWN);
    let mut paths = missing.paths[..missing.paths.len() - more].join(", ");
    if more > 0 {
        paths += &format!(" and {more} more");
    }
    let flags: Vec<String> = missing
        .fresh
        .iter()
        .map(|path| format!("--fresh {}", crate::app::cli_arg(path)))
        .collect();
    let count = missing.cases.len();
    let (cases, errors) = if count == 1 {
        ("case", "an error that names")
    } else {
        ("cases", "errors that name")
    };
    format!(
        "Warning: {count} {cases} failed with {errors} a path in the repository ({paths}), and --fresh was not given: each case runs in its own folder without the repository's files, so the recording may hold the app failing to open them. Record again with the same command plus `{}`, before the `--`.",
        flags.join(" ")
    )
}

pub fn failed_examples_note(failed: &[String], missing: Option<&FreshMissing>) -> Option<String> {
    let rest: Vec<&str> = failed
        .iter()
        .filter(|name| missing.is_none_or(|m| !m.cases.contains(name)))
        .map(String::as_str)
        .collect();
    if rest.is_empty() {
        return None;
    }
    let examples = if rest.len() == 1 {
        "example"
    } else {
        "examples"
    };
    Some(format!(
        "{} documented {examples} failed in the recording: {}. That is right if the docs show a failure. If not, the app may need files of the repository: record again with `--fresh <path>`.",
        rest.len(),
        rest.join(", ")
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn named(error: &str) -> Vec<String> {
        let run = ["python3".to_string(), "bin/stock.py".to_string()];
        named_paths(error, &run).into_iter().collect()
    }

    #[test]
    fn paths_are_read_out_of_the_errors_of_each_runtime() {
        for (error, path) in [
            (
                "FileNotFoundError: [Errno 2] No such file or directory: 'data/items.dat'",
                "data/items.dat",
            ),
            (
                "Error: ENOENT: no such file or directory, open '[CWD]/data/items.dat'",
                "data/items.dat",
            ),
            ("cat: config.txt: No such file or directory", "config.txt"),
            ("open ./data: no such file or directory", "data"),
            ("cannot read [CWD]\\data\\items.dat.", "data/items.dat"),
            (
                "FileNotFoundError: [Errno 2] No such file or directory: 'my data/items.dat'",
                "my data/items.dat",
            ),
        ] {
            assert!(
                named(error).contains(&path.to_string()),
                "{error}: {:?}",
                named(error)
            );
        }
    }

    #[test]
    fn program_names_source_places_and_bare_words_are_not_missing_files() {
        for error in [
            "usage: cli.py [-h] verb\ncli.py: error: invalid choice: 'data'",
            "stock.py: error: bad verb",
            "  File \"[REPO]/lib/store.py\", line 4, in <module>",
            "main.c:12: assertion failed",
            "unknown command data",
            "../up.txt and /etc/hosts are refused",
        ] {
            assert_eq!(named(error), Vec::<String>::new(), "{error}");
        }
    }

    #[test]
    fn an_argument_of_the_app_can_be_the_missing_file() {
        let run = |words: &[&str]| words.iter().map(|w| w.to_string()).collect::<Vec<_>>();
        let error = "app.py: config.json: No such file or directory";
        let python = run(&["python3", "-u", "app.py", "config.json"]);
        let found = named_paths(error, &python);
        assert!(found.contains("config.json") && !found.contains("app.py"));
    }

    #[test]
    fn a_file_the_case_had_is_not_missing() {
        let repo = std::env::temp_dir().join(format!("ra-fresh-missing-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&repo);
        std::fs::create_dir_all(repo.join("data")).unwrap();
        std::fs::write(repo.join("data/a.txt"), "a").unwrap();
        let find = |held: Vec<&Path>| {
            find(
                &repo,
                &[],
                [Failed {
                    name: "one",
                    error: "data/a.txt: bad line, nowhere/b.txt",
                    held,
                }],
            )
        };
        let without = find(Vec::new());
        let with = find(vec![Path::new("data/a.txt")]);
        std::fs::remove_dir_all(&repo).unwrap();
        assert_eq!(without.unwrap().paths, ["data/a.txt"]);
        assert_eq!(with, None);
    }
}
