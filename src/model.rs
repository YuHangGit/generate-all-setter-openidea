//! Source model for bean properties. Keep token offsets in UTF-8 until crossing the SDK boundary.
use std::collections::BTreeMap;
pub type Tokens<'a> = Vec<&'a str>;
pub fn ident(c: char) -> bool {
    c.is_alphanumeric() || c == '_' || c == '$'
}
pub fn lex(mut s: &str) -> Tokens<'_> {
    let mut out = vec![];
    while !s.is_empty() {
        let b = s.as_bytes();
        let c = s.chars().next().unwrap();
        if s.starts_with("//") {
            s = &s[s.find('\n').unwrap_or(s.len())..];
            continue;
        }
        if s.starts_with("/*") {
            s = &s[s.find("*/").map_or(s.len(), |i| i + 2)..];
            continue;
        }
        if c.is_whitespace() {
            s = &s[c.len_utf8()..];
            continue;
        }
        let n = if ident(c) {
            s.find(|x| !ident(x)).unwrap_or(s.len())
        } else if let Some(rest) = s.strip_prefix("\"\"\"") {
            rest.find("\"\"\"").map_or(s.len(), |i| i + 6)
        } else if c == '"' || c == '\'' {
            let mut i = 1;
            while i < b.len() {
                if b[i] == b[0] {
                    i += 1;
                    break;
                }
                if b[i] == b'\n' {
                    break;
                }
                if b[i] == b'\\' {
                    i += 1
                }
                i += 1
            }
            i.min(b.len())
        } else {
            c.len_utf8()
        };
        out.push(&s[..n]);
        s = &s[n..];
    }
    out
}
pub fn pos(s: &str, t: &str) -> usize {
    t.as_ptr() as usize - s.as_ptr() as usize
}
pub fn idx(t: &[&str], item: &str) -> usize {
    t.iter().position(|x| *x == item).unwrap_or(t.len())
}
pub fn close(t: &[&str], i: usize) -> Option<usize> {
    let end = match *t.get(i)? {
        "(" => ")",
        "[" => "]",
        "{" => "}",
        "<" => ">",
        _ => return None,
    };
    let mut n = 0;
    for j in i..t.len() {
        if t[j] == t[i] {
            n += 1
        }
        if t[j] == end {
            n -= 1;
            if n == 0 {
                return Some(j);
            }
        }
    }
    None
}
pub fn parts<'a>(t: &'a [&'a str]) -> Vec<&'a [&'a str]> {
    let (mut i, mut start, mut v) = (0, 0, vec![]);
    while i < t.len() {
        if t[i] == "," {
            v.push(&t[start..i]);
            start = i + 1
        }
        i = close(t, i).unwrap_or(i) + 1
    }
    if start < t.len() {
        v.push(&t[start..])
    }
    v
}
pub fn base(ty: &str) -> &str {
    ty.split('<')
        .next()
        .unwrap_or("")
        .rsplit('.')
        .next()
        .unwrap_or("")
        .trim_end_matches('?')
}
pub fn args(ty: &str) -> Vec<String> {
    let t = lex(ty);
    let a = idx(&t, "<");
    close(&t, a)
        .map(|b| parts(&t[a + 1..b]).iter().map(|s| s.concat()).collect())
        .unwrap_or_default()
}
fn initial(s: &str, up: bool) -> String {
    let mut it = s.chars();
    let Some(c) = it.next() else {
        return String::new();
    };
    if !up && it.clone().next().is_some_and(char::is_uppercase) && c.is_uppercase() {
        return s.into();
    }
    let mut x = if up {
        c.to_uppercase().to_string()
    } else {
        c.to_lowercase().to_string()
    };
    x.push_str(it.as_str());
    x
}
pub fn lower(s: &str) -> String {
    initial(s, false)
}
pub fn upper(s: &str) -> String {
    initial(s, true)
}
pub fn word(s: &str) -> bool {
    s.starts_with(|c: char| ident(c) && !c.is_numeric())
}
pub fn ty_end(t: &[&str]) -> usize {
    if t.is_empty() || !word(t[0]) {
        return 0;
    }
    let mut i = 1;
    while t.get(i) == Some(&".") && t.get(i + 1).is_some_and(|s| word(s)) {
        i += 2
    }
    if t.get(i) == Some(&"<") {
        i = close(t, i).map_or(i, |n| n + 1)
    }
    while t.get(i..i + 2) == Some(&["[", "]"]) {
        i += 2
    }
    if t.get(i) == Some(&"?") {
        i += 1
    }
    i
}
pub fn strip<'a>(mut t: &'a [&'a str]) -> &'a [&'a str] {
    while let Some(&x) = t.first() {
        match x {
            "public" | "protected" | "private" | "static" | "final" | "volatile" | "transient"
            | "synchronized" | "abstract" | "default" | "override" | "open" | "internal"
            | "lateinit" => t = &t[1..],
            "@" => {
                let mut i = 2.min(t.len());
                while t.get(i) == Some(&".") && i + 1 < t.len() {
                    i += 2
                }
                if t.get(i) == Some(&"(") {
                    i = close(t, i).map_or(t.len(), |j| j + 1)
                }
                t = &t[i..]
            }
            _ => break,
        }
    }
    t
}
#[derive(Default, Debug, Clone)]
pub struct Prop {
    pub name: String,
    pub ty: String,
    pub get: String,
    pub set: String,
    pub chain: bool,
    pub build: String,
}
#[derive(Default, Debug, Clone)]
pub struct Bean {
    pub props: Vec<Prop>,
    pub parent: String,
    pub super_builder: bool,
    pub factory: String,
    pub finish: String,
    pub constant: String,
}
impl Bean {
    pub fn put(&mut self, p: Prop) {
        if let Some(old) = self.props.iter_mut().find(|x| x.name == p.name) {
            if !p.get.is_empty() {
                old.get = p.get
            }
            if !p.set.is_empty() {
                old.set = p.set;
                old.chain = p.chain
            }
            if !p.build.is_empty() {
                old.build = p.build
            }
        } else {
            self.props.push(p)
        }
    }
}
fn option(s: &str, key: &str, default: &str) -> String {
    s.split_once(&format!("{key}=\""))
        .and_then(|(_, r)| r.split_once('"'))
        .map_or(default, |(v, _)| v)
        .to_string()
}
pub fn substitute(s: &str, vars: &BTreeMap<String, String>) -> String {
    lex(s)
        .iter()
        .map(|v| vars.get(*v).map_or(*v, String::as_str))
        .collect()
}
pub fn param(t: &[&str]) -> Option<(String, String)> {
    let t = strip(t);
    let n = ty_end(t);
    if n == 0 || !word(t.get(n)?) {
        return None;
    }
    Some((t[..n].concat(), t[n].into()))
}
fn members<'a>(src: &'a str, t: &'a [&'a str], multiline: bool) -> Vec<&'a [&'a str]> {
    let (mut i, mut start, mut v) = (0, 0, vec![]);
    while i < t.len() {
        if multiline
            && i > start
            && src[pos(src, t[i - 1]) + t[i - 1].len()..pos(src, t[i])].contains('\n')
            && !strip(&t[start..i]).is_empty()
        {
            v.push(&t[start..i]);
            start = i
        }
        match t[i] {
            ";" | "{" => {
                if i > start {
                    v.push(&t[start..i])
                }
                i = close(t, i).unwrap_or(i) + 1;
                start = i
            }
            "(" | "[" => i = close(t, i).unwrap_or(i) + 1,
            _ => i += 1,
        }
    }
    if start < t.len() {
        v.push(&t[start..])
    }
    v
}
pub fn bean(src: &str, ty: &str, lang: &str) -> Option<Bean> {
    let name = base(ty);
    let t = lex(src);
    let i = t
        .windows(2)
        .position(|w| matches!(w[0], "class" | "record" | "enum" | "interface") && w[1] == name)?;
    let start = t[..i]
        .iter()
        .rposition(|x| matches!(*x, ";" | "{" | "}"))
        .map_or(0, |j| j + 1);
    let ann = t[start..i].concat();
    let mut j = i + 2;
    let mut map = BTreeMap::new();
    if t.get(j) == Some(&"<") {
        let e = close(&t, j)?;
        for (p, v) in parts(&t[j + 1..e]).iter().zip(args(ty)) {
            if let Some(k) = p.first() {
                map.insert(k.to_string(), v);
            }
        }
        j = e + 1
    }
    let mut result = Bean::default();
    let record = t[i] == "record";
    let kt = lang == "kotlin";
    let groovy = lang == "groovy";
    let mut decls = vec![];
    if t.get(j) == Some(&"(") {
        let e = close(&t, j)?;
        decls = parts(&t[j + 1..e]);
        j = e + 1
    }
    if t.get(j) == Some(&"extends") || t.get(j) == Some(&":") {
        j += 1;
        let n = ty_end(&t[j..]);
        result.parent = substitute(&t[j..j + n].concat(), &map);
        j += n
    }
    let open = j + idx(&t[j..], "{");
    let end = close(&t, open).unwrap_or(t.len());
    let body = if open < t.len()
        && !(kt
            && t[j..open]
                .iter()
                .any(|x| matches!(*x, "fun" | "class" | "val" | "var")))
    {
        &t[open + 1..end]
    } else {
        &t[0..0]
    };
    if t[i] == "enum" {
        if let Some(c) = strip(body).first().filter(|c| word(c)) {
            result.constant = format!("{name}.{c}")
        }
        return Some(result);
    }
    let ms = members(src, body, kt || groovy);
    let ann = ann
        .replace("@lombok.experimental.", "@")
        .replace("@lombok.", "@");
    let builder = ann.contains("@Builder")
        || ann.contains("@SuperBuilder")
        || ms
            .iter()
            .any(|m| m.contains(&"Builder") && m.contains(&name));
    result.super_builder = ann.contains("@SuperBuilder");
    let prefix = option(&ann, "setterPrefix", "");
    if builder {
        result.factory = option(&ann, "builderMethodName", "builder");
        result.finish = option(&ann, "buildMethodName", "build")
    }
    let mut manual = None;
    decls.extend(ms);
    for raw in decls {
        let d = strip(raw);
        if d.len() < 2 {
            continue;
        }
        let attrs = raw[..raw.len() - d.len()].concat();
        let n = ty_end(d);
        if n == 0 || n >= d.len() {
            continue;
        }
        let return_type = substitute(&d[..n].concat(), &map);
        if raw.contains(&"static") {
            if d[n] == "builder" && d.get(n + 1) == Some(&"(") && d.get(n + 2) == Some(&")") {
                manual = Some(return_type)
            }
            continue;
        }
        if d.get(n + 1) == Some(&"(") {
            if raw.contains(&"private") {
                continue;
            }
            let Some(k) = close(d, n + 1) else { continue };
            let method = d[n];
            let params = &d[n + 2..k];
            let mut p = Prop::default();
            if params.is_empty() && return_type != "void" {
                let Some(key) = method.strip_prefix("get").or_else(|| {
                    method
                        .strip_prefix("is")
                        .filter(|_| matches!(return_type.as_str(), "boolean" | "Boolean"))
                }) else {
                    continue;
                };
                if key.is_empty() || key == "Class" {
                    continue;
                }
                p.name = lower(key);
                p.get = method.into();
                p.ty = return_type;
            } else if let Some(key) = method.strip_prefix("set").filter(|s| !s.is_empty()) {
                if parts(params).len() != 1 {
                    continue;
                }
                let Some((pt, _)) = param(params) else {
                    continue;
                };
                p.name = lower(key);
                p.set = method.into();
                p.ty = substitute(&pt, &map);
                p.chain = base(&return_type) == name;
            } else {
                continue;
            }
            result.put(p);
            continue;
        }
        if kt {
            if d[0] == "var" && d.get(2) == Some(&":") && !raw.contains(&"private") {
                let len = ty_end(&d[3..]);
                if len > 0 {
                    result.put(Prop {
                        name: d[1].into(),
                        ty: d[3..3 + len].concat(),
                        set: d[1].into(),
                        ..Default::default()
                    })
                }
            }
            continue;
        }
        if !word(d[n]) || matches!(d[0], "class" | "interface" | "enum" | "return" | "record") {
            continue;
        }
        let all = format!("{ann}{attrs}")
            .replace("@lombok.experimental.", "@")
            .replace("@lombok.", "@");
        let data = all.contains("@Data");
        let fluent = all.contains("fluent=true");
        let mutable = !raw.contains(&"final") && !all.contains("@Value") && !record;
        let has_set = (groovy || data || all.contains("@Setter"))
            && mutable
            && !all.contains("Setter(AccessLevel.NONE)")
            && !all.contains("Setter(AccessLevel.PRIVATE)");
        let has_get = record || data || groovy || all.contains("@Getter") || all.contains("@Value");
        for field in parts(&d[n..]) {
            let Some(&key) = field.first().filter(|s| word(s) && !s.starts_with('$')) else {
                continue;
            };
            let mut p = Prop {
                name: key.into(),
                ty: return_type.clone(),
                ..Default::default()
            };
            let boolean = p.ty == "boolean";
            let stem = if boolean
                && key
                    .strip_prefix("is")
                    .is_some_and(|s| s.starts_with(char::is_uppercase))
            {
                key[2..].to_string()
            } else {
                upper(key)
            };
            if has_set {
                p.set = if fluent {
                    key.into()
                } else {
                    format!("set{stem}")
                };
                p.chain = all.contains("chain=true") || fluent && !all.contains("chain=false")
            }
            if has_get
                && !all.contains("Getter(AccessLevel.NONE)")
                && !all.contains("Getter(AccessLevel.PRIVATE)")
            {
                p.get = if fluent || record {
                    key.into()
                } else if boolean {
                    format!("is{stem}")
                } else {
                    format!("get{stem}")
                }
            }
            if builder
                && (!raw.contains(&"final")
                    || !raw.contains(&"=")
                    || attrs.contains("Builder.Default"))
            {
                p.build = if prefix.is_empty() {
                    key.into()
                } else {
                    format!("{prefix}{}", upper(key))
                }
            }
            result.put(p)
        }
    }
    if let Some(b) = manual {
        let b = base(&b);
        if let Some(i) = t.windows(2).position(|w| w == ["class", b]) {
            let start = i + idx(&t[i..], "{");
            if let Some(e) = close(&t, start) {
                for raw in members(src, &t[start + 1..e], false) {
                    let d = strip(raw);
                    let n = ty_end(d);
                    if n == 0 || d.get(n + 1) != Some(&"(") || raw.contains(&"private") {
                        continue;
                    }
                    let Some(end) = close(d, n + 1) else { continue };
                    if base(&d[..n].concat()) == name && end == n + 2 {
                        result.factory = "builder".into();
                        result.finish = d[n].into()
                    }
                    if base(&d[..n].concat()) != b || parts(&d[n + 2..end]).len() != 1 {
                        continue;
                    }
                    if let Some((ty, _)) = param(&d[n + 2..end]) {
                        let k = d[n];
                        let key = k
                            .strip_prefix("with")
                            .or_else(|| k.strip_prefix("set"))
                            .map(lower)
                            .unwrap_or(k.into());
                        result.put(Prop {
                            name: key,
                            ty,
                            build: k.into(),
                            ..Default::default()
                        })
                    }
                }
            }
        }
    }
    Some(result)
}
