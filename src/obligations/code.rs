use std::collections::BTreeMap;
use std::path::Path;

use tree_sitter::Node;

use super::evidence::{Opened, open};
use super::standing::fnv16;
use super::{other_facts, py_file, ts_file};
use crate::lang::{Lang, syntax::named_children};

pub(super) fn digests<'a>(
    root: &Path,
    lang: Lang,
    ids: impl IntoIterator<Item = &'a str>,
) -> BTreeMap<String, String> {
    let mut by_file: BTreeMap<&str, Vec<(&str, &str)>> = BTreeMap::new();
    for id in ids {
        if let Some((file, rest)) = named(id) {
            by_file.entry(file).or_default().push((id, rest));
        }
    }
    let mut out = BTreeMap::new();
    for (file, ids) in by_file {
        let Opened::Text(text) = open(root, file) else {
            continue;
        };
        let text = crate::recording::strip_enable_blocks(text);
        let bodies = bodies(lang, file, &text);
        for (id, rest) in ids {
            if let Some(digest) = digest(lang, &text, &bodies, rest) {
                out.insert(id.to_string(), digest);
            }
        }
    }
    out
}

pub(super) fn owner(id: &str) -> &str {
    let Some((_, rest)) = named(id) else {
        return id;
    };
    if id.starts_with("error:") {
        rest.split(':').next().unwrap_or(rest)
    } else {
        rest
    }
}

fn named(id: &str) -> Option<(&str, &str)> {
    id.strip_prefix("export:")
        .or_else(|| id.strip_prefix("error:"))?
        .split_once('#')
}

type Bodies = Vec<(String, (usize, usize))>;

fn bodies(lang: Lang, file: &str, text: &str) -> Bodies {
    match lang {
        Lang::Ts => ts_file::read(file, text).bodies,
        Lang::Python => {
            let tree = crate::lang::python::parse(text);
            py_file::read(file, text, tree.as_ref(), &Default::default()).bodies
        }
        _ => other_facts(lang, file, text)
            .named
            .into_iter()
            .map(|n| {
                let range = crate::error_paths::function_bytes(lang, text, n.line);
                (n.name, range)
            })
            .collect(),
    }
}

fn digest(lang: Lang, text: &str, bodies: &Bodies, rest: &str) -> Option<String> {
    let owner = bodies
        .iter()
        .map(|(name, _)| name.as_str())
        .filter(|name| {
            rest.strip_prefix(name)
                .is_some_and(|tail| tail.is_empty() || tail.starts_with(':'))
        })
        .max_by_key(|name| name.len())?;
    let mut out = Vec::new();
    let tree = (lang == Lang::Python)
        .then(|| crate::lang::python::parse(text))
        .flatten();
    for (_, (from, to)) in bodies.iter().filter(|(name, _)| name == owner) {
        match &tree {
            Some(tree) => {
                let node = tree.root_node().descendant_for_byte_range(*from, *to)?;
                python_tokens(node, text, &mut out);
            }
            None => out.extend(plain(lang, text.get(*from..*to)?)),
        }
        out.push(b'\n');
    }
    Some(fnv16(&out))
}

fn python_tokens(node: Node, source: &str, out: &mut Vec<u8>) {
    let text = &source[node.byte_range()];
    match node.kind() {
        "comment" => return,
        "string" => {
            let body = text.strip_prefix('\'').and_then(|t| t.strip_suffix('\''));
            match body.filter(|b| !b.contains(['\'', '"', '\\'])) {
                Some(body) => out.extend(format!("\"{body}\"").into_bytes()),
                None => out.extend(text.as_bytes()),
            }
            out.push(b'\n');
            return;
        }
        "block" => {
            out.extend(b"{\n");
            for child in named_children(node) {
                python_tokens(child, source, out);
                if child.kind() != "comment" {
                    out.extend(b";\n");
                }
            }
            out.extend(b"}\n");
            return;
        }
        _ => {}
    }
    if node.child_count() == 0 {
        if text != ";" {
            out.extend(text.as_bytes());
            out.push(b'\n');
        }
        return;
    }
    let mut cursor = node.walk();
    let children: Vec<Node> = node
        .children(&mut cursor)
        .filter(|c| c.kind() != "comment")
        .collect();
    let one_tuple = node.kind() == "tuple" && children.len() <= 4;
    for (i, child) in children.iter().enumerate() {
        let closes = children
            .get(i + 1)
            .is_some_and(|next| matches!(next.kind(), ")" | "]" | "}"));
        if child.kind() == "," && closes && !one_tuple {
            continue;
        }
        python_tokens(*child, source, out);
    }
}

fn plain(lang: Lang, code: &str) -> Vec<u8> {
    let blanked = crate::lang::effects::blank(lang, code);
    let (source, kept) = (code.as_bytes(), blanked.as_bytes());
    let word = |b: u8| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'$') || b >= 0x80;
    let mut out: Vec<u8> = Vec::with_capacity(source.len());
    let mut quote = None;
    let mut space = false;
    let mut newline = false;
    let mut comment = None;
    for (i, &c) in source.iter().enumerate() {
        let blank = kept.get(i) != Some(&c);
        if let Some(q) = quote {
            if !blank && c == q {
                quote = None;
                out.push(same_quote(lang, c));
            } else {
                out.push(c);
            }
            continue;
        }
        if c.is_ascii_whitespace() {
            space = true;
            newline |= c == b'\n';
            continue;
        }
        if blank {
            let hidden = *comment.get_or_insert_with(|| opens_comment(&source[i..]));
            if hidden {
                space = true;
                continue;
            }
        } else {
            comment = None;
        }
        if newline && ends_a_statement(lang, &out, &source[i..]) {
            out.push(b'\n');
        } else if space && word(c) && out.last().is_some_and(|l| word(*l)) {
            out.push(b' ');
        }
        space = false;
        newline = false;
        if matches!(c, b')' | b']' | b'}')
            && out.last() == Some(&b',')
            && !matches!(out.iter().rev().nth(1), None | Some(b',' | b'['))
        {
            out.pop();
        }
        if !blank && matches!(c, b'"' | b'\'' | b'`') {
            quote = Some(c);
            out.push(same_quote(lang, c));
        } else {
            out.push(c);
        }
    }
    out
}

fn ends_a_statement(lang: Lang, before: &[u8], after: &[u8]) -> bool {
    let Some(last) = before.last() else {
        return false;
    };
    match lang {
        Lang::Ts => {
            let word = before
                .rsplit(|b| !b.is_ascii_alphanumeric() && !matches!(b, b'_' | b'$'))
                .next()
                .unwrap_or_default();
            after.starts_with(b"++")
                || after.starts_with(b"--")
                || [
                    &b"return"[..],
                    b"throw",
                    b"break",
                    b"continue",
                    b"yield",
                    b"async",
                ]
                .contains(&word)
        }
        Lang::Go | Lang::Kotlin | Lang::Swift | Lang::Ruby | Lang::Powershell => {
            !b",;({[".contains(last) && !b";)}]".contains(&after[0])
        }
        _ => false,
    }
}

fn same_quote(lang: Lang, c: u8) -> u8 {
    if lang == Lang::Ts && c == b'\'' {
        b'"'
    } else {
        c
    }
}

fn opens_comment(rest: &[u8]) -> bool {
    [&b"//"[..], b"/*", b"#", b"<#", b"=begin"]
        .iter()
        .any(|open| rest.starts_with(open))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn of(lang: Lang, file: &str, text: &str, rest: &str) -> String {
        digest(lang, text, &bodies(lang, file, text), rest).expect("the function is found")
    }

    #[test]
    fn a_formatter_changes_nothing_and_the_code_changes_the_digest() {
        let ts = "export function f(a: string, b: number) {\n  return g(a, 'x y', /a b/) + b // sum\n}\n";
        let same = "export function f(\n    a: string,\n    b: number,\n) {\n    /* sum */ return g(\n        a,\n        \"x y\",\n        /a b/,\n    ) + b\n}\n";
        let read = |text: &str| of(Lang::Ts, "a.ts", text, "f");
        assert_eq!(read(ts), read(same));
        for changed in [
            ts.replace("x y", "x  y"),
            ts.replace("x y", "xy"),
            ts.replace("/a b/", "/ab/"),
            ts.replace("+ b", "- b"),
            ts.replace("'x y'", "`x y`"),
            ts.replace("return g", "return\n    g"),
            ts.replace("return g", "return /* a\n */ g"),
        ] {
            assert_ne!(read(ts), read(&changed), "{changed}");
        }
    }

    #[test]
    fn python_indentation_that_moves_a_statement_changes_the_digest() {
        let py = "def f(a):\n    if a > 1:\n        g(a, 'x')\n        h()\n    return (a,)\n";
        let read = |text: &str| of(Lang::Python, "a.py", text, "f");
        let same = "def f(\n  a,\n):\n  # why\n  if a > 1:\n    g(\n      a,\n      \"x\",\n    )\n    h()\n  return (a,)\n";
        assert_eq!(read(py), read(same));
        for changed in [
            py.replace("        h()", "    h()"),
            py.replace("(a,)", "(a)"),
            py.replace("> 1", ">= 1"),
        ] {
            assert_ne!(read(py), read(&changed), "{changed}");
        }
    }

    #[test]
    fn a_method_a_class_and_a_statement_are_read_from_the_id() {
        let ts = "export class Box {\n  get(x: number) {\n    if (x < 0) throw new Error('a:b')\n    return x\n  }\n  put() { return 1 }\n}\n";
        let edited = ts.replace("return 1", "return 2");
        let read = |text: &str, rest: &str| of(Lang::Ts, "a.ts", text, rest);
        let path = "Box.get:throw new Error('a:b')";
        assert_eq!(read(ts, path), read(&edited, path));
        assert_ne!(read(ts, "Box"), read(&edited, "Box"));
        assert_eq!(
            owner("error:a.ts#Box.get:throw new Error('a:b')"),
            "Box.get"
        );
        assert_eq!(owner("export:a.ts#Box"), "Box");
    }

    #[test]
    fn a_language_read_by_lines_has_a_digest_too() {
        let go = "package a\n\nfunc F(x int) int {\n\treturn x + 1 // one\n}\n\nfunc G(x int) int {\n\treturn x\n}\n";
        let read = |text: &str| of(Lang::Go, "a.go", text, "F");
        assert_eq!(read(go), read(&go.replace("return x\n", "return x - 1\n")));
        assert_eq!(read(go), read(&go.replace("// one", "// 1")));
        assert_ne!(read(go), read(&go.replace("x + 1", "x + 2")));
        let two = go.replace("return x + 1", "y := x\n\t-g(y)\n\treturn y");
        assert_ne!(read(&two), read(&two.replace("x\n\t-g", "x - g")));
    }

    #[test]
    fn a_line_break_before_an_increment_is_code() {
        let ts = "export function f(a: number, b: number) {\n  a\n  ++b\n  return a + b\n}\n";
        let moved = ts.replace("a\n  ++b", "a++\n  b");
        let read = |text: &str| of(Lang::Ts, "a.ts", text, "f");
        assert_ne!(read(ts), read(&moved));
    }
}
