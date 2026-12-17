use crate::model::*;
use openidea_plugin::{Project, host, providers::Document, text};
use std::collections::{BTreeMap, BTreeSet};

#[derive(Clone, Debug, Default)]
pub struct Var {
    pub ty: String,
    pub name: String,
    pub start: usize,
    pub end: usize,
}
#[derive(Default)]
pub struct Context {
    pub vars: Vec<Var>,
    pub target: Option<Var>,
    pub method: Option<Var>,
    pub params: Vec<Var>,
    pub empty: bool,
    pub postfix: Option<(usize, String)>,
}
fn variable(src: &str, t: &[&str]) -> Option<Var> {
    let f = *t.first()?;
    if !word(f)
        || matches!(
            f,
            "class"
                | "return"
                | "import"
                | "package"
                | "throw"
                | "new"
                | "interface"
                | "enum"
                | "extends"
                | "instanceof"
                | "record"
                | "static"
                | "public"
                | "private"
                | "protected"
                | "final"
                | "void"
                | "fun"
                | "else"
                | "throws"
                | "abstract"
                | "default"
        )
    {
        return None;
    }
    let n = ty_end(t);
    let name = *t.get(n)?;
    if !word(name) {
        return None;
    }
    let mut ty = t[..n].concat();
    if matches!(f, "def" | "val" | "var") || t.get(n + 1) == Some(&":") {
        let k = if t.get(n + 1) == Some(&":") {
            n + 2
        } else if t.get(n + 1) == Some(&"=") {
            n + 2 + usize::from(t.get(n + 2) == Some(&"new"))
        } else {
            return None;
        };
        let z = ty_end(t.get(k..)?);
        if z == 0 {
            return None;
        }
        ty = t[k..k + z].concat().trim_end_matches("<>").to_string()
    } else if !matches!(
        t.get(n + 1),
        None | Some(&("=" | ";" | "," | ")" | ":" | "{" | "}"))
    ) {
        return None;
    }
    let end = pos(src, name) + name.len();
    Some(Var {
        ty,
        name: name.into(),
        start: pos(src, f),
        end,
    })
}
pub fn context(src: &str, at: usize, lang: &str) -> Context {
    let mut c = Context::default();
    let t = lex(src);
    let line = src[..at].rfind('\n').map_or(0, |p| p + 1);
    let right = src[at..].find('\n').map_or(src.len(), |i| at + i);
    let lhs = src[line..at].trim_start();
    let caret = t.partition_point(|s| pos(src, s) < at);
    if let Some((v, s)) = lhs.rsplit_once('.')
        && word(v)
        && v.chars().all(ident)
        && s.chars().all(ident)
        && src[at..right]
            .trim()
            .strip_suffix(';')
            .unwrap_or_else(|| src[at..right].trim())
            .trim()
            .is_empty()
        && t[..caret]
            .iter()
            .rev()
            .take(3)
            .any(|x| *x == v && pos(src, x) == at - lhs.len())
    {
        c.postfix = Some((at - lhs.len(), s.into()));
    }
    // Only retain declarations from blocks still open at the caret.
    let mut scopes = vec![0];
    let mut params_start = BTreeMap::new();
    let mut open = vec![];
    let mut paired = BTreeMap::new();
    let mut parens = vec![];
    for (i, s) in t.iter().enumerate() {
        match *s {
            "(" => parens.push(i),
            ")" => {
                if let Some(a) = parens.pop() {
                    paired.insert(i, a);
                }
            }
            "{" if i < caret => open.push(i),
            "}" if i < caret => {
                open.pop();
            }
            _ => {}
        }
    }
    for i in 0..t.len() {
        let p = pos(src, t[i]);
        if p > right {
            break;
        }
        if t[i] == "{" {
            scopes.push(params_start.remove(&p).unwrap_or(c.vars.len()));
            continue;
        }
        if t[i] == "}" {
            if scopes.len() > 1 && i < caret {
                c.vars.truncate(scopes.pop().unwrap())
            }
            continue;
        }
        if i > 0
            && matches!(
                t[i - 1],
                "." | "@" | "new" | "import" | "package" | "class" | "interface" | "enum"
            )
        {
            continue;
        }
        if let Some(mut v) = variable(src, &t[i..]) {
            let next = i + ty_end(&t[i..]) + 1;
            if t.get(next) == Some(&"(") {
                continue;
            }
            let semi = t[next..]
                .iter()
                .take_while(|x| !matches!(**x, "{" | "}" | ";"))
                .count()
                + next;
            let param_line = t.get(next) == Some(&")") || t.get(next) == Some(&",");
            if param_line {
                let Some(&b) = t[next..].iter().find(|x| matches!(**x, "{" | ";")) else {
                    continue;
                };
                if b != "{" {
                    continue;
                }
                params_start.entry(pos(src, b)).or_insert(c.vars.len());
                v.end = pos(src, b) + 1
            } else if t.get(semi) == Some(&";") && lang == "java" {
                v.end = pos(src, t[semi]) + 1
            } else {
                v.end = src[v.end..].find('\n').map_or(src.len(), |j| v.end + j)
            }
            // An unclosed declaration in the editor is not a statement yet.
            if lang == "java" && !param_line && t.get(semi) != Some(&";") {
                continue;
            }
            if p >= line && p <= right && at <= v.end && (c.target.is_none() || at >= p) {
                c.target = Some(v.clone())
            }
            if p <= at {
                c.vars.push(v)
            }
        }
    }
    if let Some((start, _)) = &c.postfix {
        let key = lhs.split('.').next().unwrap_or("");
        c.target = c
            .vars
            .iter()
            .rev()
            .find(|v| v.name == key)
            .cloned()
            .or_else(|| {
                key.starts_with(char::is_uppercase).then(|| Var {
                    ty: key.into(),
                    name: key.into(),
                    start: *start,
                    end: at,
                })
            });
    }
    if lang != "java" {
        return c;
    }
    // Recognise method signatures as well as a caret on an empty method body.
    if let Some(b) =
        (0..t.len()).find(|&k| t[k] == "{" && pos(src, t[k]) >= at && pos(src, t[k]) <= right)
    {
        open.push(b)
    }
    for &b in open.iter().rev() {
        let Some(end) = (0..b)
            .rev()
            .take_while(|i| !matches!(t[*i], "{" | "}" | ";"))
            .find(|&i| t[i] == ")")
        else {
            continue;
        };
        let Some(&a) = paired.get(&end) else { continue };
        if a < 2
            || !word(t[a - 1])
            || matches!(
                t[a - 1],
                "if" | "for" | "switch" | "catch" | "while" | "try" | "synchronized"
            )
        {
            continue;
        }
        let start = t[..a - 1]
            .iter()
            .rposition(|x| matches!(*x, ";" | "{" | "}"))
            .map_or(0, |i| i + 1);
        let sig = strip(&t[start..a - 1]);
        if sig.is_empty() || sig.contains(&"new") || sig.contains(&"=") {
            continue;
        }
        let Some(e) = close(&t, b) else { continue };
        c.empty = e == b + 1;
        c.method = Some(Var {
            ty: sig.concat(),
            name: t[a - 1].into(),
            start: pos(src, sig[0]),
            end: pos(src, t[b]) + 1,
        });
        for part in parts(&t[a + 1..end]) {
            if let Some((ty, name)) = param(part) {
                c.params.push(Var {
                    ty,
                    name,
                    start: pos(src, part[0]),
                    end: pos(src, t[b]) + 1,
                })
            }
        }
        break;
    }
    c
}

fn imports(s: &str) -> BTreeMap<String, String> {
    let t = lex(s);
    let mut m = BTreeMap::new();
    for (i, x) in t.iter().enumerate() {
        if *x == "import" && t.get(i + 1) != Some(&"static") {
            let n = ty_end(&t[i + 1..]);
            let full = t[i + 1..i + 1 + n].concat();
            if n > 0 {
                m.insert(base(&full).into(), full);
            }
        }
    }
    m
}
pub struct Sources<'a> {
    pub doc: &'a Document,
    project: Option<Project>,
    pub fast: bool,
    pub known: BTreeMap<String, String>,
    cache: BTreeMap<String, Bean>,
}
impl<'a> Sources<'a> {
    pub fn new(doc: &'a Document, fast: bool) -> Self {
        Self {
            doc,
            project: host::project_of(&doc.path),
            fast,
            known: imports(&doc.text),
            cache: BTreeMap::new(),
        }
    }
    fn external(&self, name: &str, at: usize) -> Option<(String, String)> {
        let p = self.project.as_ref()?;
        let mut files = BTreeSet::new();
        if !self.fast && at < self.doc.text.len() && self.doc.text.is_char_boundary(at) {
            let point = text::position(&self.doc.text, at);
            if let Ok(locations) = p.lsp_type_definition(&self.doc.path, point) {
                for loc in locations {
                    if loc.path.starts_with("jdt://") {
                        if let Some(src) = binary_bean(p, &loc.path, name) {
                            return Some((loc.path, src));
                        }
                        continue;
                    }
                    if loc.path != self.doc.path
                        && let Ok(src) = p.read_file(&loc.path)
                        && bean(&src, name, language(&loc.path)).is_some()
                    {
                        return Some((loc.path, src));
                    }
                }
            }
        }
        if let Ok(symbols) = p.symbols(name, 64) {
            for s in symbols {
                if s.name == name
                    && s.location.path != self.doc.path
                    && matches!(
                        s.kind.as_str(),
                        "class" | "record" | "enum" | "interface" | "type" | "struct"
                    )
                {
                    files.insert(s.location.path);
                }
            }
        }
        if files.is_empty() {
            let dir = self.doc.path.rsplit_once('/').map_or("", |v| v.0);
            let ext = match self.doc.language.as_str() {
                "kotlin" => "kt",
                "groovy" => "groovy",
                _ => "java",
            };
            let near = format!("{dir}/{name}.{ext}");
            if let Ok(s) = p.read_file(&near)
                && self.matches(&s, name)
            {
                return Some((near, s));
            }
            if !self.fast {
                for ext in [ext, "java", "kt", "groovy"]
                    .into_iter()
                    .collect::<BTreeSet<_>>()
                {
                    if let Ok(paths) = p.find_files(&format!("**/{name}.{ext}"), 24) {
                        files.extend(paths)
                    }
                    if !files.is_empty() {
                        break;
                    }
                }
            }
        }
        // An incomplete search cannot establish that a simple class name is unique.
        if files.len() > 12 {
            return None;
        }
        let mut candidates = vec![];
        for path in files.into_iter().take(12) {
            if let Ok(src) = p.read_file(&path)
                && src.len() <= 2_000_000
                && self.matches(&src, name)
                && bean(&src, name, language(&path)).is_some()
            {
                candidates.push((path, src))
            }
        }
        if candidates.len() > 1 {
            let package = package(&self.doc.text);
            candidates.retain(|(_, s)| crate::context::package(s) == package)
        }
        (candidates.len() == 1).then(|| candidates.remove(0))
    }
    fn matches(&self, s: &str, name: &str) -> bool {
        self.known
            .get(name)
            .is_none_or(|fq| fq == &format!("{}.{name}", package(s)))
    }
    pub fn resolve(&mut self, ty: &str, at: usize) -> Bean {
        self.load(ty, at, 0)
    }
    fn load(&mut self, ty: &str, at: usize, depth: usize) -> Bean {
        let name = base(ty);
        if depth >= 10 || !word(name) || !name.chars().all(ident) || self.cache.len() > 64 {
            return Bean::default();
        }
        if let Some(found) = self.cache.get(ty) {
            return found.clone();
        }
        self.cache.insert(ty.into(), Bean::default());
        let mut b = if let Some(local) = bean(&self.doc.text, ty, &self.doc.language) {
            local
        } else if let Some((path, src)) = self.external(name, at) {
            for (key, val) in imports(&src) {
                self.known.entry(key).or_insert(val);
            }
            let pkg = package(&src);
            if !pkg.is_empty() {
                self.known
                    .entry(name.into())
                    .or_insert(format!("{pkg}.{name}"));
            }
            bean(&src, ty, language(&path)).unwrap_or_default()
        } else {
            Bean::default()
        };
        if !b.parent.is_empty() {
            let parent = self.load(&b.parent, usize::MAX, depth + 1);
            for mut p in parent.props {
                if !b.props.iter().any(|x| x.name == p.name) {
                    if !b.super_builder {
                        p.build.clear()
                    }
                    b.props.push(p)
                }
            }
        }
        self.cache.insert(ty.into(), b.clone());
        b
    }
    pub fn dependencies(&self) -> String {
        let mut hints = self.doc.text.clone();
        if let Some(p) = &self.project {
            for file in ["pom.xml", "build.gradle", "build.gradle.kts"] {
                if let Ok(s) = p.read_file(file) {
                    hints.push_str(&s)
                }
            }
        }
        hints
    }
}
pub fn language(path: &str) -> &'static str {
    if path.ends_with(".kt") {
        "kotlin"
    } else if path.ends_with(".groovy") {
        "groovy"
    } else {
        "java"
    }
}
pub fn package(src: &str) -> String {
    let t = lex(src);
    let i = idx(&t, "package");
    if i == t.len() {
        return String::new();
    }
    let r = &t[i + 1..];
    r[..ty_end(r)].concat()
}

// JDT may expose dependency types only as virtual documents. Read the
// outline and method signatures without trying to open a virtual URI as a file.
fn binary_bean(project: &Project, uri: &str, name: &str) -> Option<String> {
    let symbols = project.lsp_document_symbols(uri).ok()?;
    let mut methods = Vec::new();
    for item in symbols
        .iter()
        .filter(|s| {
            s.kind == "method"
                && s.container
                    .as_deref()
                    .is_none_or(|owner| base(owner) == name)
        })
        .take(128)
    {
        let method = item.name.split('(').next()?.trim();
        if !method.chars().all(ident) || !["set", "get", "is"].iter().any(|p| method.starts_with(p))
        {
            continue;
        }
        let signature = project
            .lsp_hover_info(uri, item.location.range.start)
            .ok()
            .flatten()
            .unwrap_or_default();
        let signature = signature
            .lines()
            .find(|l| l.contains(&format!("{method}(")))
            .unwrap_or(&item.name);
        if signature.contains("private ") || signature.contains("static ") {
            continue;
        }
        let Some((left, right)) = signature.split_once('(') else {
            continue;
        };
        let Some((args, after)) = right.split_once(')') else {
            continue;
        };
        let ret = left
            .split_whitespace()
            .rev()
            .nth(1)
            .or_else(|| after.trim().strip_prefix(':').map(str::trim))
            .unwrap_or("void");
        if method.starts_with("set") {
            let tokens = lex(args);
            if parts(&tokens).len() != 1 {
                continue;
            }
            let n = ty_end(&tokens);
            if n == 0 {
                continue;
            }
            methods.push(format!("{ret} {method}({} value);", tokens[..n].concat()))
        } else if args.is_empty() && ret != "void" {
            methods.push(format!("{ret} {method}();"))
        }
    }
    (!methods.is_empty()).then(|| format!("class {name} {{ {} }}", methods.join("\n")))
}
