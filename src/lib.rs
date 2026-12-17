// SPDX-License-Identifier: GPL-2.0-or-later
mod context;
mod generate;
mod model;
mod template;
use context::*;
use generate::*;
use openidea_plugin::{
    Error, Invocation, PickItem, Plugin, Position, Range, TextEdit, host,
    providers::{CodeAction, CompletionItem, CompletionKind, CompletionList, Document, Providers},
    register_plugin, text,
};

#[derive(Default)]
pub struct GenerateAllSetter;
register_plugin!(GenerateAllSetter, providers, completion_list);

fn options(d: &Document, c: &Context) -> Vec<(&'static str, &'static str)> {
    if !matches!(d.language.as_str(), "java" | "kotlin" | "groovy") {
        return vec![];
    }
    let mut v = vec![];
    if c.target.is_some() {
        if d.language != "java" {
            return vec![COMMANDS[0]];
        }
        if let Some((_, prefix)) = &c.postfix {
            return COMMANDS[..5]
                .iter()
                .copied()
                .filter(|(op, _)| op.starts_with(prefix))
                .collect();
        }
        v.extend_from_slice(&COMMANDS[..9]);
        if !c
            .vars
            .iter()
            .any(|s| c.target.as_ref().is_some_and(|t| s.start < t.start))
        {
            v.retain(|(id, _)| *id != "from")
        }
    }
    if c.empty
        && let Some(m) = &c.method
        && m.ty != "void"
    {
        if !c.params.is_empty() {
            v.extend_from_slice(&COMMANDS[9..11])
        }
        if collection(&m.ty) {
            v.push(COMMANDS[11])
        }
    }
    v
}
fn edit(s: &str, a: usize, b: usize, value: String) -> TextEdit {
    TextEdit {
        range: Range::new(text::position(s, a), text::position(s, b)),
        text: value,
    }
}
fn indent_before(s: &str, at: usize) -> &str {
    let line = s[..at].rsplit('\n').next().unwrap_or("");
    &line[..line.len() - line.trim_start().len()]
}
fn build(
    d: &Document,
    c: &Context,
    op: &str,
    at: usize,
    g: &mut Generator,
) -> Result<Vec<TextEdit>, Error> {
    let s = &d.text;

    let mut selected = None;
    if op == "from" {
        let target = c.target.as_ref().ok_or("Select a target variable.")?;
        let mut choices = vec![];
        for x in c
            .vars
            .iter()
            .rev()
            .filter(|v| v.start < target.start && v.name != target.name)
        {
            if !choices.iter().any(|p: &PickItem| p.key == x.name) {
                choices.push(PickItem::new(&x.name, &format!("{} {}", x.ty, x.name)))
            }
        }
        selected = Some(if choices.len() == 1 {
            choices[0].key.clone()
        } else {
            host::pick("Copy properties from", &choices)?.ok_or(Error::Cancelled)?
        })
    }
    let code = g.render(op, c, selected.as_deref())?;
    if code.trim().is_empty() {
        return Err("No properties matched.".into());
    }
    let nl = if s.contains("\r\n") { "\r\n" } else { "\n" };
    let unit = if s.lines().any(|l| l.starts_with('\t')) {
        "\t"
    } else {
        "    "
    };
    let method = matches!(op, "return" | "convert" | "convertbuilder");
    let anchor = if method {
        c.method.as_ref()
    } else {
        c.target.as_ref()
    }
    .ok_or("Select a variable or method.")?;
    let mut indent = indent_before(s, anchor.start).to_string();
    let (a, b, pre, post) = if let Some((p, _)) = &c.postfix {
        indent = indent_before(s, *p).to_string();
        let rest = s[at..].split('\n').next().unwrap_or("");
        let end = at + rest.find(';').map_or(0, |i| i + 1);
        (*p, end, String::new(), String::new())
    } else {
        let mut offset = anchor.end;
        if offset > s.len() {
            return Err(Error::Stale);
        }
        let tail = s[offset..]
            .split('\n')
            .next()
            .unwrap_or("")
            .trim_end_matches('\r');
        let brace = s[..offset].ends_with('{');
        let suffix = if brace && tail.trim_start().starts_with('}') {
            format!("{nl}{indent}")
        } else {
            String::new()
        };
        if brace {
            indent.push_str(unit)
        }
        if tail.trim_start().starts_with("//") {
            offset += tail.len()
        }
        if !brace && d.language == "java" {
            let tokens = model::lex(&s[..offset]);
            let depth = tokens.iter().fold(0i32, |n, x| match *x {
                "{" => n + 1,
                "}" => n - 1,
                _ => n,
            });
            if depth == 1 {
                let body = code
                    .lines()
                    .map(|l| format!("{indent}{unit}{l}"))
                    .collect::<Vec<_>>()
                    .join(nl);
                let start = s[..anchor.start]
                    .rsplit([';', '{', '}'])
                    .next()
                    .unwrap_or("");
                let prefix = if model::lex(start).contains(&"static") {
                    "static "
                } else {
                    ""
                };
                let block = format!("{nl}{indent}{prefix}{{{nl}{body}{nl}{indent}}}");
                return Ok(with_imports(
                    s,
                    edit(s, offset, offset, block),
                    std::mem::take(&mut g.imports),
                    nl,
                ));
            }
        }
        (offset, offset, format!("{nl}{indent}"), suffix)
    };
    let body = code
        .lines()
        .map(|l| {
            if unit == "\t" {
                let n = l.len() - l.trim_start().len();
                format!("{}{}", "\t".repeat(n / 4), l.trim_start())
            } else {
                l.to_string()
            }
        })
        .collect::<Vec<_>>()
        .join(&format!("{nl}{indent}"));
    Ok(with_imports(
        s,
        edit(s, a, b, format!("{pre}{body}{post}")),
        std::mem::take(&mut g.imports),
        nl,
    ))
}
fn with_imports(
    s: &str,
    main: TextEdit,
    imports: std::collections::BTreeSet<String>,
    nl: &str,
) -> Vec<TextEdit> {
    let mut v = vec![main];
    if imports.is_empty() {
        return v;
    }
    let tokens = model::lex(s);
    let mut anchor = 0;
    for (i, x) in tokens.iter().enumerate() {
        if matches!(*x, "class" | "interface" | "enum" | "record") {
            break;
        }
        if matches!(*x, "package" | "import")
            && let Some(semi) = tokens[i..].iter().find(|t| **t == ";")
        {
            anchor = model::pos(s, semi) + 1;
        }
    }
    let body = imports
        .into_iter()
        .map(|p| format!("import {p};"))
        .collect::<Vec<_>>()
        .join(nl);
    let block = if anchor == 0 {
        format!("{body}{nl}{nl}")
    } else {
        format!("{nl}{body}{nl}")
    };
    v.push(edit(s, anchor, anchor, block));
    v
}

impl Plugin for GenerateAllSetter {
    fn run_command(
        &mut self,
        _id: &str,
        ctx: &Invocation,
        _arg: Option<&str>,
    ) -> Result<Option<String>, Error> {
        let e = ctx
            .editor()
            .ok_or("Focus a Java, Kotlin or Groovy editor.")?;
        let snap = e.document()?;
        let doc = Document {
            path: e.path(),
            language: e.language(),
            text: snap.text,
            version: snap.version,
        };
        let range = *e
            .selections()?
            .first()
            .ok_or("Place the caret on a variable.")?;
        let at = text::offset(&doc.text, range.start).ok_or(Error::Stale)?;
        let c = context(&doc.text, at, &doc.language);
        let choices = options(&doc, &c)
            .iter()
            .map(|(k, v)| PickItem::new(k, v))
            .collect::<Vec<_>>();
        if choices.is_empty() {
            return Err(
                "Place the caret on a variable declaration or in an empty conversion method."
                    .into(),
            );
        }
        let op = host::pick("GenerateAllSetter", &choices)?.ok_or(Error::Cancelled)?;
        e.apply_edits(
            doc.version,
            &build(
                &doc,
                &c,
                &op,
                at,
                &mut Generator::new(Sources::new(&doc, false))?,
            )?,
        )?;
        Ok(None)
    }
}
impl Providers for GenerateAllSetter {
    fn completion_list(&mut self, d: &Document, at: Position, _: Option<&str>) -> CompletionList {
        let mut list = CompletionList::default();
        if d.language != "java" {
            return list;
        }
        let Some(offset) = text::offset(&d.text, at) else {
            return list;
        };
        let before = d.text[..offset]
            .rsplit('\n')
            .next()
            .unwrap_or("")
            .trim_start();
        let Some((name, key)) = before.split_once('.') else {
            return list;
        };
        if !model::word(name)
            || !name.chars().all(model::ident)
            || !COMMANDS[..5].iter().any(|x| x.0.starts_with(key))
        {
            return list;
        }
        list.incomplete = true;
        let c = context(&d.text, offset, &d.language);
        if c.postfix.is_none() {
            return list;
        }
        // Resolve each bean once per keystroke, even when several postfix items match.
        let Ok(mut generator) = Generator::new(Sources::new(d, true)) else {
            return list;
        };
        for (op, title) in options(d, &c) {
            if name.starts_with(char::is_uppercase) != (op == "allbuilder") {
                continue;
            }
            if let Ok(mut edits) = build(d, &c, op, offset, &mut generator) {
                let change = edits.remove(0);
                let mut item = CompletionItem::new(op, CompletionKind::Snippet);
                item.replace = Some(change.range);
                item.insert_text = change.text;
                item.detail = Some(title.into());
                item.filter_text = Some(op.into());
                item.additional_edits = edits;
                list.items.push(item)
            }
        }
        list
    }
    fn code_actions(&mut self, d: &Document, r: Range) -> Vec<CodeAction> {
        let Some(at) = text::offset(&d.text, r.start) else {
            return vec![];
        };
        let c = context(&d.text, at, &d.language);
        options(d, &c)
            .into_iter()
            .map(|(key, label)| CodeAction {
                title: label.into(),
                kind: Some("refactor.rewrite".into()),
                preferred: false,
                edits: vec![],
                data: Some(format!("{}:{at}:{key}", d.version)),
            })
            .collect()
    }
    fn resolve_code_action(
        &mut self,
        d: &Document,
        mut a: CodeAction,
    ) -> Result<CodeAction, Error> {
        let data = a.data.take().ok_or(Error::Stale)?;
        let mut pieces = data.split(':');
        let version = pieces.next().and_then(|s| s.parse().ok());
        let at = pieces
            .next()
            .and_then(|s| s.parse().ok())
            .ok_or(Error::Stale)?;
        let key = pieces.next().ok_or(Error::Stale)?;
        if Some(d.version) != version || !d.text.is_char_boundary(at) {
            return Err(Error::Stale);
        }
        let c = context(&d.text, at, &d.language);
        if !options(d, &c).iter().any(|x| x.0 == key) {
            return Err(Error::Stale);
        }
        a.edits = vec![(
            d.path.clone(),
            build(d, &c, key, at, &mut Generator::new(Sources::new(d, false))?)?,
        )];
        Ok(a)
    }
}
