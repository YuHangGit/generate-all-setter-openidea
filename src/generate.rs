use crate::{context::*, model::*};
use openidea_plugin::host;
use std::collections::{BTreeMap, BTreeSet};

pub const COMMANDS: [(&str, &str); 12] = [
    ("allset", "Generate all setters with defaults"),
    ("allsetn", "Generate all setters without defaults"),
    ("allget", "Generate all getters"),
    ("allaccessor", "Generate an accessor chain"),
    ("allbuilder", "Generate a builder chain"),
    ("from", "Copy matching properties from a variable"),
    ("assert", "Assert all getters"),
    ("nonnull", "Assert not null"),
    ("template", "Generate from custom template"),
    ("convert", "Generate a setter converter"),
    ("convertbuilder", "Generate a builder converter"),
    ("return", "Generate a default return value"),
];

pub struct Generator<'a> {
    pub sources: Sources<'a>,
    pub imports: BTreeSet<String>,
    defaults: BTreeMap<String, String>,
    guava: bool,
    used: BTreeSet<String>,
}
fn boxed(t: &str) -> &str {
    match base(t) {
        "int" | "Int" => "Integer",
        "long" => "Long",
        "boolean" => "Boolean",
        "double" => "Double",
        "float" => "Float",
        "char" => "Character",
        "short" => "Short",
        "byte" => "Byte",
        x => x,
    }
}
fn compatible(a: &str, b: &str) -> bool {
    a == b || (!a.contains('<') && !b.contains('<') && boxed(a) == boxed(b))
}
pub fn collection(ty: &str) -> bool {
    matches!(
        base(ty),
        "List" | "Set" | "Map" | "Optional" | "Collection" | "ArrayList" | "HashSet" | "HashMap"
    )
}
impl<'a> Generator<'a> {
    pub fn new(sources: Sources<'a>) -> Result<Self, String> {
        let settings = host::setting_string("defaults").unwrap_or_else(|| "{}".into());
        let defaults = serde_json::from_str(&settings)
            .map_err(|_| "Check the JSON in Default expressions by type.")?;
        let used = BTreeSet::new();
        Ok(Self {
            sources,
            imports: BTreeSet::new(),
            defaults,
            guava: host::setting_bool("guava").unwrap_or(false),
            used,
        })
    }
    fn fresh(&mut self, name: &str) -> String {
        let mut v = match name {
            "class" | "default" | "new" | "return" | "switch" | "public" | "private"
            | "package" | "import" | "abstract" | "void" | "enum" | "record" | "boolean"
            | "short" | "int" | "byte" | "float" | "double" | "long" | "char" | "static"
            | "interface" | "final" | "this" | "super" | "native" | "assert" | "case" | "if"
            | "else" | "synchronized" | "extends" | "implements" | "throw" | "throws" | "break"
            | "continue" | "while" | "try" | "catch" | "finally" | "instanceof" | "true"
            | "false" | "null" | "for" | "do" | "protected" | "transient" | "volatile"
            | "strictfp" | "const" | "goto" => format!("{name}Value"),
            _ => name.to_string(),
        };
        let mut i = 2;
        while !self.used.insert(v.clone()) {
            v = format!("{name}{i}");
            i += 1
        }
        v
    }
    fn import(&mut self, path: &str) -> String {
        let simple = base(path);
        if self.sources.doc.language != "java" {
            return path.into();
        }
        let Some((pkg, _)) = path.rsplit_once('.') else {
            return path.into();
        };
        let text = &self.sources.doc.text;
        if self
            .imports
            .iter()
            .any(|import| base(import) == simple && import != path)
        {
            return path.into();
        }
        if let Some(conflict) = self.sources.known.get(simple)
            && conflict != path
        {
            return path.into();
        }
        if pkg != "java.lang"
            && package(text) != pkg
            && !text.contains(&format!("import {pkg}.*;"))
            && !text.contains(&format!("import {path};"))
        {
            self.imports.insert(path.into());
        }
        simple.into()
    }
    fn import_type(&mut self, ty: &str) -> String {
        let mut s = String::new();
        let mut prev = "";
        for token in lex(ty) {
            if prev != "."
                && word(token)
                && let Some(full) = self.sources.known.get(token).cloned()
            {
                s.push_str(&self.import(&full))
            } else {
                s.push_str(token)
            }
            if matches!(token, "," | "extends" | "super") {
                s.push(' ')
            }
            prev = token;
        }
        s
    }
    fn value(&mut self, ty: &str) -> String {
        let t = base(ty);
        if let Some(x) = self.defaults.get(ty).or_else(|| self.defaults.get(t)) {
            return x.clone();
        }
        let kt = self.sources.doc.language == "kotlin";
        if kt {
            if ty.ends_with('?') {
                return "null".into();
            }
            match t {
                "List" | "MutableList" => return "mutableListOf()".into(),
                "Set" | "MutableSet" => return "mutableSetOf()".into(),
                "Map" | "MutableMap" => return "mutableMapOf()".into(),
                "Byte" | "Short" => return "0".into(),
                _ => {}
            }
        }
        if let Some(element) = ty.strip_suffix("[]") {
            return format!("new {}[0]", self.import_type(element));
        }
        let short = match t {
            "String" | "CharSequence" => "\"\"",
            "boolean" | "Boolean" => "false",
            "Integer" | "Int" | "int" => "0",
            "long" | "Long" => "0L",
            "Double" | "double" => {
                if kt {
                    "0.0"
                } else {
                    "0.0D"
                }
            }
            "Float" | "float" => "0.0F",
            "short" | "Short" => "(short) 0",
            "byte" | "Byte" => "(byte) 0",
            "Character" | "Char" | "char" => "'\\0'",
            "BigDecimal" | "BigInteger" => {
                return format!("{}.ZERO", self.import(&format!("java.math.{t}")));
            }
            "Date" => {
                return if kt {
                    "java.util.Date()".into()
                } else {
                    format!("new {}()", self.import("java.util.Date"))
                };
            }
            "Instant" | "LocalDate" | "LocalDateTime" | "LocalTime" | "ZonedDateTime"
            | "OffsetDateTime" => {
                return format!("{}.now()", self.import(&format!("java.time.{t}")));
            }
            "Optional" => return format!("{}.empty()", self.import("java.util.Optional")),
            "List" | "Collection" | "ArrayList" | "Set" | "HashSet" | "Map" | "HashMap" => {
                let (class, util) = match t {
                    "Set" | "HashSet" => ("HashSet", "Sets"),
                    "Map" | "HashMap" => ("HashMap", "Maps"),
                    _ => ("ArrayList", "Lists"),
                };
                if self.guava {
                    return format!(
                        "{}.new{class}()",
                        self.import(&format!("com.google.common.collect.{util}"))
                    );
                }
                return format!("new {}<>()", self.import(&format!("java.util.{class}")));
            }
            _ => {
                let b = self.sources.resolve(ty, usize::MAX);
                if !b.constant.is_empty() {
                    self.import_type(t);
                    return b.constant;
                }
                if kt {
                    return "TODO()".into();
                }
                "null"
            }
        };
        short.into()
    }
    fn engine(&self) -> String {
        let choice = host::setting_string("engine").unwrap_or_else(|| "Auto".into());
        if choice != "Auto" {
            return choice;
        }
        let hints = self.sources.dependencies();
        for s in [&self.sources.doc.text, &hints] {
            for (dep, name) in [
                ("assertj", "AssertJ"),
                ("junit.jupiter", "JUnit 5"),
                ("junit-jupiter", "JUnit 5"),
                ("org.testng", "TestNG"),
                ("org.junit.", "JUnit 4"),
                ("junit:junit", "JUnit 4"),
                ("<artifactId>junit</artifactId>", "JUnit 4"),
            ] {
                if s.contains(dep) {
                    return name.into();
                }
            }
        }
        "JDK".into()
    }
    fn assertion(&mut self, engine: &str, actual: &str, expected: Option<String>) -> String {
        if engine == "JDK" {
            return if let Some(e) = expected {
                format!(
                    "assert {}.equals({e}, {actual});",
                    self.import("java.util.Objects")
                )
            } else {
                format!("assert {actual} != null;")
            };
        }
        let api = self.import(match engine {
            "JUnit 4" => "org.junit.Assert",
            "JUnit 5" => "org.junit.jupiter.api.Assertions",
            "TestNG" => "org.testng.Assert",
            _ => "org.assertj.core.api.Assertions",
        });
        match (engine, expected) {
            ("AssertJ", Some(e)) => format!("{api}.assertThat({actual}).isEqualTo({e});"),
            ("AssertJ", None) => format!("{api}.assertThat({actual}).isNotNull();"),
            ("TestNG", Some(e)) => format!("{api}.assertEquals({actual}, {e});"),
            (_, Some(e)) => format!("{api}.assertEquals({e}, {actual});"),
            (_, None) => format!("{api}.assertNotNull({actual});"),
        }
    }
    fn template(&mut self, v: &Var, b: &Bean) -> Result<String, String> {
        let template = host::setting_string("template").unwrap_or_else(|| {
            "#foreach($field in $fields)$variableName.$field.setter($field.value);\n#end".into()
        });
        if template.contains("$theClass.methods") {
            return crate::template::methods(
                &template,
                &v.name,
                &v.ty,
                &b.props,
                &self.sources.known,
            );
        }
        let tpl = template
            .replace("$className", &v.ty)
            .replace("$variableName", &v.name)
            .replace("\\n", "\n");
        if tpl.contains("#if")
            || tpl.contains("#set")
            || tpl.contains("#include")
            || tpl.contains("#parse")
        {
            return Err(
                "Use a single #foreach loop and field placeholders in the template.".into(),
            );
        }
        let Some((before, rest)) = tpl.split_once("#foreach($field in $fields)") else {
            if tpl.contains('#') {
                return Err("Check the template loop.".into());
            }
            return Ok(tpl);
        };
        let (body, after) = rest
            .split_once("#end")
            .ok_or("Close the template loop with #end.")?;
        let mut s = before.to_string();
        for p in &b.props {
            if body.contains("$field.setter") && p.set.is_empty()
                || body.contains("$field.getter") && p.get.is_empty()
            {
                continue;
            }
            let mut row = body
                .replace("$field.name", &p.name)
                .replace("$field.type", &p.ty)
                .replace("$field.setter", &p.set)
                .replace("$field.getter", &p.get);
            if row.contains("$field.value") {
                row = row.replace("$field.value", &self.value(&p.ty))
            }
            s.push_str(&row);
            if s.len() > 200_000 {
                return Err("The generated template is too long.".into());
            }
        }
        s.push_str(after);
        Ok(s.trim().into())
    }
    pub fn render(
        &mut self,
        op: &str,
        c: &Context,
        source: Option<&str>,
    ) -> Result<String, String> {
        self.used.clear();
        self.imports.clear();
        self.used
            .extend(c.vars.iter().chain(c.params.iter()).map(|v| v.name.clone()));
        if op == "return" || op.starts_with("convert") {
            return self.method(op, c);
        }
        let v = c
            .target
            .as_ref()
            .ok_or("Place the caret on a variable declaration.")?;
        let name = &v.name;
        if op == "nonnull" {
            return Ok(self.assertion(&self.engine(), name, None));
        }
        let b = self.sources.resolve(&v.ty, v.start);
        if op == "template" {
            return self.template(v, &b);
        }
        if op == "from" {
            let src = c
                .vars
                .iter()
                .rev()
                .find(|s| Some(s.name.as_str()) == source)
                .ok_or("Select a source variable.")?;
            return self.assign(&b, name, std::slice::from_ref(src), false, &v.ty);
        }
        let mut lines = Vec::new();
        let engine = if op == "assert" {
            self.engine()
        } else {
            String::new()
        };
        let lang = self.sources.doc.language.as_str();
        for p in &b.props {
            match op {
                "allset" | "allsetn" if !p.set.is_empty() => {
                    let value = if op == "allset" {
                        if let Some(arg) = c.params.iter().find(|a| {
                            a.name == p.name && a.name != *name && compatible(&a.ty, &p.ty)
                        }) {
                            arg.name.clone()
                        } else {
                            self.value(&p.ty)
                        }
                    } else {
                        String::new()
                    };
                    let set = &p.set;
                    lines.push(match lang {
                        "kotlin" => format!("{name}.{set} = {value}"),
                        "groovy" => format!("{name}.{set}({value})"),
                        _ => format!("{name}.{set}({value});"),
                    })
                }
                "allget" if !p.get.is_empty() => {
                    let local = self.fresh(&p.name);
                    let ty = self.import_type(&p.ty);
                    lines.push(format!("{ty} {local} = {name}.{}();", p.get))
                }
                "assert" if !p.get.is_empty() => {
                    let value = self.value(&p.ty);
                    lines.push(self.assertion(&engine, &format!("{name}.{}()", p.get), Some(value)))
                }
                "allaccessor" if p.chain && !p.set.is_empty() => {
                    lines.push(format!(".{}({})", p.set, self.value(&p.ty)))
                }
                "allbuilder" if !p.build.is_empty() && !b.factory.is_empty() => {
                    lines.push(format!(".{}({})", p.build, self.value(&p.ty)))
                }
                _ => {}
            }
        }
        if lines.is_empty() {
            return Err(format!(
                "No matching methods found for {}. Check the type and project index.",
                v.ty
            ));
        }
        Ok(match op {
            "allaccessor" => format!("{name}\n    {};", lines.join("\n    ")),
            "allbuilder" => format!(
                "{}.{}()\n    {}\n    .{}();",
                v.ty.split('<').next().unwrap_or(&v.ty),
                b.factory,
                lines.join("\n    "),
                b.finish
            ),
            _ => lines.join("\n"),
        })
    }
    fn assign(
        &mut self,
        b: &Bean,
        target: &str,
        sources: &[Var],
        builder: bool,
        ty: &str,
    ) -> Result<String, String> {
        let mut lines = vec![];
        let src: Vec<_> = sources
            .iter()
            .map(|v| (v, self.sources.resolve(&v.ty, v.start)))
            .collect();
        for dest in &b.props {
            let setter = if builder { &dest.build } else { &dest.set };
            if setter.is_empty() {
                continue;
            }
            let Some(expr) = src.iter().find_map(|(v, bean)| {
                if v.name.eq_ignore_ascii_case(&dest.name) && compatible(&v.ty, &dest.ty) {
                    return Some(v.name.clone());
                }
                bean.props
                    .iter()
                    .find(|p| {
                        !p.get.is_empty()
                            && p.name.eq_ignore_ascii_case(&dest.name)
                            && compatible(&p.ty, &dest.ty)
                    })
                    .map(|p| format!("{}.{}()", v.name, p.get))
            }) else {
                continue;
            };
            lines.push(if builder {
                format!(".{setter}({expr})")
            } else {
                format!("{target}.{setter}({expr});")
            })
        }
        if lines.is_empty() {
            return Err("No matching readable and writable properties found.".into());
        }
        if builder {
            if b.factory.is_empty() {
                return Err("No builder factory found.".into());
            }
            Ok(format!(
                "{}.{}()\n    {}\n    .{}()",
                ty.split('<').next().unwrap_or(ty),
                b.factory,
                lines.join("\n    "),
                b.finish
            ))
        } else {
            Ok(lines.join("\n"))
        }
    }
    fn method(&mut self, op: &str, c: &Context) -> Result<String, String> {
        let m = c
            .method
            .as_ref()
            .filter(|_| c.empty)
            .ok_or("Place the caret inside an empty method.")?;
        if op == "return" {
            let val = self.value(&m.ty);
            return Ok(format!("return {val};"));
        }
        let builder = op == "convertbuilder";
        let list = matches!(
            base(&m.ty),
            "List" | "Collection" | "ArrayList" | "Set" | "HashSet"
        );
        let mut rows = vec![];
        let mut inputs = c.params.clone();
        let mut indent = "";
        let ty = if list {
            let src = inputs
                .iter()
                .find(|p| {
                    matches!(
                        base(&p.ty),
                        "List" | "Collection" | "ArrayList" | "Set" | "HashSet"
                    )
                })
                .cloned()
                .ok_or("A collection parameter is required.")?;
            let st = args(&src.ty)
                .into_iter()
                .next()
                .ok_or("Specify a source element type.")?;
            let dest = args(&m.ty)
                .into_iter()
                .next()
                .ok_or("Specify a target element type.")?;
            let item = self.fresh("item");
            let result = self.fresh("results");
            rows.push(format!("if ({} == null) return null;", src.name));
            rows.push(format!("{} {result} = {};", m.ty, self.value(&m.ty)));
            rows.push(format!("for ({st} {item} : {}) {{", src.name));
            rows.push(format!("    if ({item} == null) continue;"));
            inputs = vec![Var {
                ty: st,
                name: item,
                start: src.start,
                end: 0,
            }];
            indent = "    ";
            (dest, Some(result))
        } else {
            for v in &inputs {
                if !matches!(
                    v.ty.as_str(),
                    "int" | "long" | "double" | "boolean" | "float" | "char" | "short" | "byte"
                ) {
                    rows.push(format!("if ({} == null) return null;", v.name))
                }
            }
            (m.ty.clone(), None)
        };
        let target = self.fresh(&lower(base(&ty.0)));
        let b = self.sources.resolve(&ty.0, m.start);
        let chain = self.assign(&b, &target, &inputs, builder, &ty.0)?;
        let body = if builder {
            format!("{} {target} = {chain};", ty.0)
        } else {
            format!("{} {target} = new {}();\n{chain}", ty.0, ty.0)
        };
        for line in body.lines() {
            rows.push(format!("{indent}{line}"))
        }
        if let Some(result) = ty.1 {
            rows.push(format!("    {result}.add({target});"));
            rows.push("}".into());
            rows.push(format!("return {result};"))
        } else {
            rows.push(format!("return {target};"))
        }
        Ok(rows.join("\n"))
    }
}
