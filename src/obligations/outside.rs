use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};

use tree_sitter::Node;

use super::facts::Lines;
use crate::lang::syntax::{self, named_children, text};

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum Effect {
    File,
    Network,
    Process,
}

impl Effect {
    pub(crate) fn words(self, calls: usize) -> &'static str {
        match (self, calls) {
            (Self::File, 1) => "changes a file",
            (Self::File, _) => "change files",
            (Self::Network, 1) => "uses the network",
            (Self::Network, _) => "use the network",
            (Self::Process, 1) => "starts or signals a program",
            (Self::Process, _) => "start or signal programs",
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(super) enum Mode {
    #[default]
    Absent,
    Written(String),
    Computed,
}

impl Mode {
    fn writes(&self) -> bool {
        match self {
            Self::Absent => false,
            Self::Written(mode) => mode.contains(['w', 'a', 'x', '+']),
            Self::Computed => true,
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(super) struct Call {
    pub owner: String,
    pub line: u32,
    pub target: Option<String>,
    pub names: Vec<String>,
    pub mode: Mode,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) struct Outside {
    pub owner: String,
    pub line: u32,
    pub effect: Effect,
    pub call: String,
}

pub(super) fn reached(calls: &[Call], from: BTreeSet<String>) -> BTreeSet<String> {
    let mut edges: BTreeMap<&str, BTreeSet<&str>> = BTreeMap::new();
    for call in calls {
        edges
            .entry(call.owner.as_str())
            .or_default()
            .extend(call.names.iter().map(String::as_str));
    }
    let mut out = from;
    let mut queue: Vec<String> = out.iter().cloned().collect();
    while let Some(owner) = queue.pop() {
        for name in edges.get(owner.as_str()).into_iter().flatten() {
            if out.insert((*name).to_string()) {
                queue.push((*name).to_string());
            }
        }
    }
    out
}

pub(super) fn found(
    calls: &[Call],
    reached: &BTreeSet<String>,
    effect: fn(&Call) -> Option<Effect>,
) -> Vec<Outside> {
    let mut out: Vec<Outside> = calls
        .iter()
        .filter(|c| reached.contains(&c.owner))
        .filter_map(|c| {
            Some(Outside {
                owner: c.owner.clone(),
                line: c.line,
                effect: effect(c)?,
                call: c.target.clone().unwrap_or_default(),
            })
        })
        .collect();
    out.sort();
    out.dedup();
    out
}

pub(super) fn ts_effect(call: &Call) -> Option<Effect> {
    let target = call.target.as_deref()?;
    let (module, member) = target.rsplit_once('.').unwrap_or((target, ""));
    let module = module.strip_suffix(".default").unwrap_or(module);
    let module = module.strip_suffix(".promises").unwrap_or(module);
    let member = member.strip_suffix("Sync").unwrap_or(member);
    let starts = |heads: &[&str]| heads.iter().any(|h| member.starts_with(h));
    match module {
        "fs" | "fs/promises" | "fs-extra" | "graceful-fs" => {
            let writes = starts(&[
                "write",
                "append",
                "rm",
                "unlink",
                "mkdir",
                "mkdtemp",
                "rename",
                "copyFile",
                "cp",
                "truncate",
                "ftruncate",
                "chmod",
                "fchmod",
                "lchmod",
                "chown",
                "fchown",
                "lchown",
                "symlink",
                "link",
                "utimes",
                "futimes",
                "lutimes",
                "createWriteStream",
                "output",
                "ensure",
                "remove",
                "move",
                "emptyDir",
            ]) || (matches!(member, "copy"))
                || (member == "open" && call.mode.writes());
            writes.then_some(Effect::File)
        }
        "child_process" => starts(&["exec", "spawn", "fork"]).then_some(Effect::Process),
        "execa" | "cross-spawn" => Some(Effect::Process),
        "http" | "https" | "http2" => {
            matches!(member, "get" | "request" | "connect" | "createServer")
                .then_some(Effect::Network)
        }
        "net" | "tls" => matches!(member, "connect" | "createConnection" | "createServer")
            .then_some(Effect::Network),
        "dgram" => (member == "createSocket").then_some(Effect::Network),
        "axios" | "node-fetch" | "got" | "undici" => Some(Effect::Network),
        "Bun" => match member {
            "write" => Some(Effect::File),
            "spawn" => Some(Effect::Process),
            _ => None,
        },
        "Deno" => {
            if starts(&[
                "write", "remove", "mkdir", "rename", "copyFile", "truncate", "makeTemp", "create",
                "symlink", "link", "chmod", "chown", "utime",
            ]) {
                Some(Effect::File)
            } else if starts(&["connect", "listen", "serve"]) {
                Some(Effect::Network)
            } else if matches!(member, "Command" | "run" | "kill") {
                Some(Effect::Process)
            } else {
                None
            }
        }
        "process" => (member == "kill").then_some(Effect::Process),
        "navigator" => (member == "sendBeacon").then_some(Effect::Network),
        _ => match target {
            "fetch" | "XMLHttpRequest" | "WebSocket" | "EventSource" | "axios" | "node-fetch"
            | "got" | "undici" => Some(Effect::Network),
            "execa" | "cross-spawn" => Some(Effect::Process),
            _ => None,
        },
    }
}

pub(super) fn py_effect(call: &Call) -> Option<Effect> {
    let target = call.target.as_deref()?;
    let (module, member) = target.rsplit_once('.').unwrap_or(("", target));
    match module {
        "" | "io" | "codecs" | "gzip" | "bz2" | "lzma" if member == "open" => {
            call.mode.writes().then_some(Effect::File)
        }
        "pathlib" => match member {
            "open" => call.mode.writes().then_some(Effect::File),
            _ => (PATH_WRITES.contains(&member) || PATH_ONLY.contains(&member))
                .then_some(Effect::File),
        },
        "os" if matches!(
            member,
            "remove"
                | "unlink"
                | "rename"
                | "renames"
                | "replace"
                | "mkdir"
                | "makedirs"
                | "rmdir"
                | "removedirs"
                | "symlink"
                | "link"
                | "truncate"
                | "chmod"
                | "chown"
                | "utime"
                | "mkfifo"
        ) =>
        {
            Some(Effect::File)
        }
        "os" if matches!(member, "system" | "popen" | "fork" | "kill" | "killpg")
            || ["exec", "spawn", "posix_spawn"]
                .iter()
                .any(|h| member.starts_with(h)) =>
        {
            Some(Effect::Process)
        }
        "shutil" => (member.starts_with("copy")
            || matches!(
                member,
                "move" | "rmtree" | "chown" | "make_archive" | "unpack_archive"
            ))
        .then_some(Effect::File),
        "tempfile" => matches!(
            member,
            "NamedTemporaryFile" | "mkstemp" | "mkdtemp" | "TemporaryFile" | "TemporaryDirectory"
        )
        .then_some(Effect::File),
        "subprocess" => matches!(
            member,
            "run"
                | "call"
                | "check_call"
                | "check_output"
                | "Popen"
                | "getoutput"
                | "getstatusoutput"
        )
        .then_some(Effect::Process),
        "requests" | "httpx" | "aiohttp" => matches!(
            member,
            "get"
                | "post"
                | "put"
                | "patch"
                | "delete"
                | "head"
                | "options"
                | "request"
                | "stream"
                | "Session"
                | "session"
                | "Client"
                | "AsyncClient"
                | "ClientSession"
        )
        .then_some(Effect::Network),
        "urllib.request" => matches!(member, "urlopen" | "urlretrieve").then_some(Effect::Network),
        "urllib3" => (member == "PoolManager" || member == "request").then_some(Effect::Network),
        "http.client" => member.starts_with("HTTP").then_some(Effect::Network),
        "socket" => matches!(member, "socket" | "create_connection" | "create_server")
            .then_some(Effect::Network),
        "smtplib" => member.starts_with("SMTP").then_some(Effect::Network),
        "ftplib" => member.starts_with("FTP").then_some(Effect::Network),
        _ => None,
    }
}

const PATH_WRITES: [&str; 2] = ["write_text", "write_bytes"];
const PATH_ONLY: [&str; 9] = [
    "open",
    "touch",
    "unlink",
    "mkdir",
    "rmdir",
    "rename",
    "replace",
    "chmod",
    "symlink_to",
];

pub(super) fn python_calls(source: &str, tree: &tree_sitter::Tree) -> Vec<Call> {
    let root = tree.root_node();
    let lines = Lines::new(source);
    let own = Bound::read(root, source);
    let uses_pathlib = own
        .imported
        .values()
        .any(|path| path.starts_with("pathlib"));
    let mut out = Vec::new();
    syntax::walk(root, |node| {
        if node.kind() != "call" {
            return;
        }
        let Some(function) = node.child_by_field_name("function") else {
            return;
        };
        let (owner, class) = owner_of(node, source);
        let member = (function.kind() == "attribute")
            .then(|| function.child_by_field_name("attribute"))
            .flatten()
            .map(|a| text(a, source));
        let mut target = own.resolve(function, source);
        let mut mode_at = 1;
        if target.is_none()
            && let Some(member) = member
            && uses_pathlib
            && (PATH_WRITES.contains(&member)
                || (PATH_ONLY.contains(&member) && own.is_path(function, source)))
        {
            target = Some(format!("pathlib.{member}"));
            mode_at = 0;
        }
        let mut names = Vec::new();
        if function.kind() == "identifier" {
            let name = text(function, source);
            names.push(name.to_string());
            names.push(format!("{name}.__init__"));
        }
        if let (Some(member), Some(class)) = (member, &class)
            && function.child_by_field_name("object").is_some_and(|o| {
                matches!(text(o, source), "self" | "cls") || text(o, source) == class
            })
        {
            names.push(format!("{class}.{member}"));
        }
        let arguments = node
            .child_by_field_name("arguments")
            .map(named_children)
            .unwrap_or_default();
        names.extend(
            arguments
                .iter()
                .filter(|a| a.kind() == "identifier")
                .map(|a| text(*a, source).to_string()),
        );
        out.push(Call {
            owner,
            line: lines.at(u32::try_from(node.start_byte()).unwrap_or(u32::MAX)),
            target,
            names,
            mode: python_mode(&arguments, mode_at, source),
        });
    });
    out
}

fn python_mode(arguments: &[Node], at: usize, source: &str) -> Mode {
    let keyword = arguments.iter().find(|a| {
        a.kind() == "keyword_argument"
            && a.child_by_field_name("name")
                .is_some_and(|n| text(n, source) == "mode")
    });
    let spread = arguments.iter().any(|a| a.kind().contains("splat"));
    let positional = || {
        arguments
            .iter()
            .filter(|a| !matches!(a.kind(), "keyword_argument" | "comment"))
            .nth(at)
            .copied()
    };
    match keyword
        .and_then(|k| k.child_by_field_name("value"))
        .or_else(positional)
    {
        Some(mode) if mode.kind() == "string" => Mode::Written(
            text(mode, source)
                .trim_matches(|c| matches!(c, '"' | '\''))
                .to_string(),
        ),
        Some(_) => Mode::Computed,
        None if spread => Mode::Computed,
        None => Mode::Absent,
    }
}

struct Bound {
    imported: HashMap<String, String>,
    defined: HashSet<String>,
}

impl Bound {
    fn read(root: Node, source: &str) -> Self {
        let mut out = Self {
            imported: HashMap::new(),
            defined: HashSet::new(),
        };
        syntax::walk(root, |node| match node.kind() {
            "import_statement" | "import_from_statement" => out.import(node, source),
            "function_definition" | "class_definition" | "assignment" => {
                let field = if node.kind() == "assignment" {
                    "left"
                } else {
                    "name"
                };
                let inside = std::iter::successors(node.parent(), Node::parent)
                    .any(|n| matches!(n.kind(), "function_definition" | "class_definition"));
                if let Some(name) = node.child_by_field_name(field)
                    && name.kind() == "identifier"
                    && !inside
                {
                    out.defined.insert(text(name, source).to_string());
                }
            }
            _ => {}
        });
        out
    }

    fn import(&mut self, node: Node, source: &str) {
        let module = node.child_by_field_name("module_name");
        let from = module.map_or(String::new(), |m| format!("{}.", text(m, source)));
        for child in named_children(node) {
            if Some(child) == module {
                continue;
            }
            let (name, local) = match child.kind() {
                "aliased_import" => (
                    child.child_by_field_name("name"),
                    child.child_by_field_name("alias"),
                ),
                "dotted_name" => (Some(child), None),
                _ => continue,
            };
            let Some(name) = name.map(|n| text(n, source)) else {
                continue;
            };
            let (local, path) = match local {
                Some(alias) => (text(alias, source), name),
                None => {
                    let first = name.split('.').next().unwrap_or(name);
                    (first, first)
                }
            };
            self.imported
                .insert(local.to_string(), format!("{from}{path}"));
        }
    }

    fn resolve(&self, callee: Node, source: &str) -> Option<String> {
        let mut first = callee;
        while first.kind() == "attribute" {
            first = first.child_by_field_name("object")?;
        }
        if first.kind() != "identifier" {
            return None;
        }
        let name = text(first, source);
        if self.defined.contains(name) || is_local(callee, name, source) {
            return None;
        }
        let path = match self.imported.get(name) {
            Some(path) => path.as_str(),
            None if name == "open" && first == callee => "open",
            None => return None,
        };
        let rest: String = source[first.end_byte()..callee.end_byte()]
            .chars()
            .filter(|c| !c.is_whitespace())
            .collect();
        Some(format!("{path}{rest}"))
    }

    fn is_path(&self, callee: Node, source: &str) -> bool {
        callee
            .child_by_field_name("object")
            .filter(|o| o.kind() == "call")
            .and_then(|o| o.child_by_field_name("function"))
            .and_then(|f| self.resolve(f, source))
            .is_some_and(|name| name == "pathlib.Path")
    }
}

fn class_of(node: Node, source: &str) -> Option<String> {
    let mut up = node.parent()?;
    if up.kind() == "decorated_definition" {
        up = up.parent()?;
    }
    let class = (up.kind() == "block").then(|| up.parent()).flatten()?;
    (class.kind() == "class_definition")
        .then(|| class.child_by_field_name("name"))
        .flatten()
        .map(|n| text(n, source).to_string())
}

fn owner_of(node: Node, source: &str) -> (String, Option<String>) {
    let function = std::iter::successors(node.parent(), Node::parent)
        .find(|n| n.kind() == "function_definition");
    let Some((function, name)) =
        function.and_then(|f| Some((f, text(f.child_by_field_name("name")?, source))))
    else {
        return ("(module)".to_string(), None);
    };
    match class_of(function, source) {
        Some(class) => (format!("{class}.{name}"), Some(class)),
        None => (name.to_string(), None),
    }
}

fn is_local(node: Node, name: &str, source: &str) -> bool {
    std::iter::successors(node.parent(), Node::parent)
        .filter(|n| matches!(n.kind(), "function_definition" | "lambda"))
        .any(|function| {
            let taken = function
                .child_by_field_name("parameters")
                .map(named_children)
                .unwrap_or_default()
                .into_iter()
                .any(|p| {
                    let named = p
                        .child_by_field_name("name")
                        .or_else(|| p.named_child(0))
                        .unwrap_or(p);
                    text(named, source) == name
                });
            let mut assigned = false;
            syntax::walk(function, |n| {
                assigned |= n.kind() == "assignment"
                    && n.child_by_field_name("left")
                        .is_some_and(|l| l.kind() == "identifier" && text(l, source) == name);
            });
            taken || assigned
        })
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Reference {
    pub root: Root,
    pub members: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) enum Root {
    Name(String),
    Module(String),
}

impl Reference {
    pub fn name(name: &str) -> Self {
        Self {
            root: Root::Name(name.to_string()),
            members: Vec::new(),
        }
    }

    pub fn module(specifier: &str) -> Self {
        let specifier = specifier.strip_prefix("node:").unwrap_or(specifier);
        Self {
            root: Root::Module(specifier.to_string()),
            members: Vec::new(),
        }
    }

    #[must_use]
    pub fn member(mut self, name: &str) -> Self {
        if name != "default" {
            self.members.push(name.to_string());
        }
        self
    }
}

const GLOBALS: [&str; 8] = [
    "fetch",
    "XMLHttpRequest",
    "WebSocket",
    "EventSource",
    "process",
    "navigator",
    "Bun",
    "Deno",
];
const GLOBAL_OBJECTS: [&str; 4] = ["globalThis", "window", "self", "global"];
const FOLLOWED: usize = 16;

#[derive(Debug, Default)]
pub(super) struct Scopes {
    parents: Vec<usize>,
    open: Vec<usize>,
    bound: HashMap<(usize, String), Option<Reference>>,
    calls: Vec<(usize, Option<Reference>, Call)>,
}

impl Scopes {
    fn here(&self) -> usize {
        self.open.last().copied().unwrap_or(0)
    }

    pub fn enter(&mut self) {
        self.parents.push(self.here());
        self.open.push(self.parents.len());
    }

    pub fn leave(&mut self) {
        self.open.pop();
    }

    pub fn bind(&mut self, name: &str, to: Option<Reference>) {
        let here = self.here();
        self.bound.entry((here, name.to_string())).or_insert(to);
    }

    pub fn call(&mut self, callee: Option<Reference>, call: Call) {
        let here = self.here();
        self.calls.push((here, callee, call));
    }

    pub fn finish(mut self) -> Vec<Call> {
        let calls = std::mem::take(&mut self.calls);
        calls
            .into_iter()
            .map(|(scope, callee, call)| Call {
                target: callee.and_then(|c| self.resolve(scope, &c, 0)),
                ..call
            })
            .collect()
    }

    fn resolve(&self, from: usize, reference: &Reference, followed: usize) -> Option<String> {
        if followed > FOLLOWED {
            return None;
        }
        let with = |head: &str, members: &[String]| {
            std::iter::once(head)
                .chain(members.iter().map(String::as_str))
                .collect::<Vec<_>>()
                .join(".")
        };
        let members = reference.members.as_slice();
        let name = match &reference.root {
            Root::Module(module) => return Some(with(module, members)),
            Root::Name(name) => name,
        };
        let mut scope = from;
        loop {
            match self.bound.get(&(scope, name.clone())) {
                Some(Some(to)) => {
                    return Some(with(&self.resolve(scope, to, followed + 1)?, members));
                }
                Some(None) => return None,
                None if scope == 0 => break,
                None => scope = self.parents[scope - 1],
            }
        }
        match members {
            [first, rest @ ..] if GLOBAL_OBJECTS.contains(&name.as_str()) => {
                GLOBALS.contains(&first.as_str()).then(|| with(first, rest))
            }
            _ => GLOBALS
                .contains(&name.as_str())
                .then(|| with(name, members)),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ts(source: &str) -> Vec<(String, u32, Effect, String)> {
        let calls = super::super::ts_file::read("a.ts", source).calls;
        list(&calls, ts_effect)
    }

    fn py(source: &str) -> Vec<(String, u32, Effect, String)> {
        let tree = crate::lang::python::parse(source).unwrap();
        list(&python_calls(source, &tree), py_effect)
    }

    fn list(
        calls: &[Call],
        effect: fn(&Call) -> Option<Effect>,
    ) -> Vec<(String, u32, Effect, String)> {
        let roots = calls
            .iter()
            .map(|c| c.owner.clone())
            .filter(|o| !o.starts_with("unused"))
            .collect();
        found(calls, &reached(calls, roots), effect)
            .into_iter()
            .map(|o| (o.owner, o.line, o.effect, o.call))
            .collect()
    }

    fn one(
        owner: &str,
        line: u32,
        effect: Effect,
        call: &str,
    ) -> Vec<(String, u32, Effect, String)> {
        vec![(owner.into(), line, effect, call.into())]
    }

    #[test]
    fn typescript_calls_are_followed_through_the_imports() {
        use Effect::{File, Network, Process};
        for (source, effect, call) in [
            (
                "import { appendFileSync } from 'node:fs'\nexport function f(a: string) { appendFileSync('x', a) }",
                File,
                "fs.appendFileSync",
            ),
            (
                "import { writeFile as save } from 'fs/promises'\nexport const f = async (a: string) => { await save('x', a) }",
                File,
                "fs/promises.writeFile",
            ),
            (
                "import fs from 'fs'\nexport function f(a: string) { fs.promises.writeFile('x', a) }",
                File,
                "fs.promises.writeFile",
            ),
            (
                "import * as fs from 'fs'\nexport function f(a: string) { const { rmSync } = fs; rmSync(a) }",
                File,
                "fs.rmSync",
            ),
            (
                "const { writeFileSync: w } = require('fs')\nexports.f = function (a) { w('x', a) }",
                File,
                "fs.writeFileSync",
            ),
            (
                "import fs from 'fs'\nexport function f(a: string) { return fs.openSync(a, 'a') }",
                File,
                "fs.openSync",
            ),
            (
                "import { execFileSync } from 'child_process'\nexport function f(a: string) { return execFileSync(a) }",
                Process,
                "child_process.execFileSync",
            ),
            (
                "import https from 'https'\nexport function f(a: string) { https.get(a) }",
                Network,
                "https.get",
            ),
            (
                "export async function f(a: string) {\n return (await fetch(a)).status }",
                Network,
                "fetch",
            ),
            (
                "export function f(a: string) {\n return new WebSocket(a) }",
                Network,
                "WebSocket",
            ),
            (
                "import axios from 'axios'\nexport function f(a: string) { return axios.post(a) }",
                Network,
                "axios.post",
            ),
            (
                "import fs from 'fs'\nexport function f(a: string) { return fs.mkdtempSync(a) }",
                File,
                "fs.mkdtempSync",
            ),
            (
                "import fs from 'fs'\nexport function f(a: [string, string]) { return fs.openSync(...a, 'r') }",
                File,
                "fs.openSync",
            ),
            (
                "export function f(a: string) {\n return new Deno.Command(a) }",
                Process,
                "Deno.Command",
            ),
        ] {
            assert_eq!(ts(source), one("f", 2, effect, call), "{source}");
        }
    }

    #[test]
    fn typescript_names_that_are_not_the_module_are_quiet() {
        for source in [
            "function appendFileSync(a: string) { return a }\nexport function f(a: string) { return appendFileSync(a) }",
            "import { appendFileSync } from './mine'\nexport function f(a: string) { return appendFileSync(a) }",
            "import { appendFileSync } from 'fs'\nexport function f(appendFileSync: (a: string) => string) { return appendFileSync('a') }",
            "export function f(a: string) { /* fs.writeFileSync('x', a) */ return 'fetch(a)' + a }",
            "export function f(fetch: (a: string) => string) { return fetch('a') }",
            "import fs from 'fs'\nexport function f(a: string) { return fs.readFileSync(a, 'utf8') + fs.existsSync(a) + fs.openSync(a, 'r') }",
            "import { open } from './door'\nexport function f(a: string) { return open(a, 'w') }",
        ] {
            assert_eq!(ts(source), [], "{source}");
        }
    }

    #[test]
    fn python_calls_are_followed_through_the_imports() {
        use Effect::{File, Network, Process};
        for (source, effect, call) in [
            (
                "def f(a):\n    with open('x', 'a') as h: h.write(a)\n",
                File,
                "open",
            ),
            ("def f(a):\n    return open(a, mode='w')\n", File, "open"),
            ("def f(a, m):\n    return open(a, m)\n", File, "open"),
            ("import os\ndef f(a): os.remove(a)\n", File, "os.remove"),
            (
                "from shutil import rmtree as rm\ndef f(a): rm(a)\n",
                File,
                "shutil.rmtree",
            ),
            (
                "from pathlib import Path\ndef f(a): Path('x').write_text(a)\n",
                File,
                "pathlib.write_text",
            ),
            (
                "import subprocess as sp\ndef f(a): return sp.run([a])\n",
                Process,
                "subprocess.run",
            ),
            (
                "import requests\ndef f(a): return requests.post(a).text\n",
                Network,
                "requests.post",
            ),
            (
                "from urllib import request\ndef f(a): return request.urlopen(a)\n",
                Network,
                "urllib.request.urlopen",
            ),
        ] {
            assert_eq!(py(source), one("f", 2, effect, call), "{source}");
        }
    }

    #[test]
    fn python_names_that_are_not_the_module_are_quiet() {
        for source in [
            "def open(a, m):\n    return a\n\ndef f(a):\n    return open(a, 'w')\n",
            "from door import open\ndef f(a):\n    return open(a, 'w')\n",
            "def f(a):\n    # open(a, 'w')\n    return 'open(a, \"w\")' + a\n",
            "def f(a):\n    return open(a).read() + open(a, 'rb').read()\n",
            "import requests\ndef f(requests):\n    return requests.get('a')\n",
            "def f(os):\n    return os.remove('a')\n",
            "from pathlib import Path\ndef f(door):\n    door.unlink()\n    return door.open('w')\n",
            "def f(a):\n    open = a.opener\n    return open(a, 'w')\n",
            "from pathlib import Path\ndef f(a):\n    return Path(a).name + Path('x').read_text()\n",
            "class Door:\n    def open(self, a, m):\n        return a\n\ndef f(a):\n    return Door().open(a, 'w')\n",
        ] {
            assert_eq!(py(source), [], "{source}");
        }
    }

    #[test]
    fn a_helper_counts_when_an_export_reaches_it() {
        let source = "import { rmSync } from 'fs'\nfunction unused(a: string) { rmSync(a) }\nfunction gone(a: string) { rmSync(a) }\nfunction middle(a: string) { gone(a) }\nexport function f(a: string[]) { a.forEach(middle) }\n";
        let calls = super::super::ts_file::read("a.ts", source).calls;
        let owners = reached(&calls, BTreeSet::from(["f".to_string()]));
        let found = found(&calls, &owners, ts_effect);
        assert_eq!(found.len(), 1, "{found:?}");
        assert_eq!((found[0].owner.as_str(), found[0].line), ("gone", 3));
        let class = "import { rmSync } from 'fs'\nexport class Box {\n  get(a: string) { return this.drop(a) }\n  private drop(a: string) { rmSync(a) }\n}\n";
        let calls = super::super::ts_file::read("a.ts", class).calls;
        assert!(reached(&calls, BTreeSet::from(["Box.get".to_string()])).contains("Box.drop"));
    }
}
