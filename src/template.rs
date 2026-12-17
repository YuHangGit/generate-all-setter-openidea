//! Interpret the setter example using only strings. No Java calls or scripts.
use crate::model::{Prop, base};
fn literal(v: &str) -> Result<String, String> {
    let val = v.trim();
    if let Some(q) = val.strip_prefix('"').and_then(|s| s.strip_suffix('"')) {
        return Ok(q.replace("\"\"", "\""));
    }
    if matches!(val, "true" | "false" | "null") || val.parse::<i64>().is_ok() {
        return Ok(val.into());
    }
    Err("Use a quoted string or literal as the template default.".into())
}
fn condition(s: &str, p: &Prop, ty: &str) -> Result<bool, String> {
    let s = s.trim();
    if s == "$method.hasParameters()" {
        return Ok(!p.set.is_empty());
    }
    for (prefix, val) in [
        ("$parameterType.equals(", ty),
        ("$method.name.startsWith(", p.set.as_str()),
        ("$method.name.equals(", p.set.as_str()),
    ] {
        if let Some(rhs) = s.strip_prefix(prefix).and_then(|x| x.strip_suffix(')')) {
            let arg = literal(rhs)?;
            return Ok(if prefix.contains("startsWith") {
                val.starts_with(&arg)
            } else {
                val == arg
            });
        }
    }
    Err("Unsupported template condition. Use a setter name or parameter type.".into())
}
fn canonical(ty: &str, known: &std::collections::BTreeMap<String, String>) -> String {
    if let Some(fq) = known.get(ty) {
        return fq.clone();
    }
    match ty {
        "Integer" | "Long" | "String" | "Double" | "Float" | "Short" | "Character" | "Byte"
        | "Boolean" => format!("java.lang.{ty}"),
        "Date" => format!("java.util.{ty}"),
        "BigDecimal" | "BigInteger" => format!("java.math.{ty}"),
        "LocalDate" | "LocalTime" | "LocalDateTime" => format!("java.time.{ty}"),
        _ => ty.into(),
    }
}
pub fn methods(
    template: &str,
    variable: &str,
    class: &str,
    props: &[Prop],
    known: &std::collections::BTreeMap<String, String>,
) -> Result<String, String> {
    let template = template.replace("\\n", "\n");
    let mut lines = template
        .lines()
        .map(str::trim)
        .filter(|s| {
            !s.is_empty() && !s.starts_with("##") && !(s.starts_with("#*") && s.ends_with("*#"))
        })
        .collect::<Vec<_>>();
    let error = "Use one template directive per line inside a method loop.";
    if lines.first() != Some(&"#foreach($method in $theClass.methods)")
        || lines.pop() != Some("#end")
    {
        return Err(error.into());
    }
    let mut out = vec![];
    let mut size = 0usize;
    if lines.len().saturating_mul(props.len()) > 200_000 {
        return Err("The template contains too many operations.".into());
    }
    for p in props.iter().filter(|p| !p.set.is_empty()) {
        let ty = canonical(&p.ty, known);
        let mut value = String::new();
        // Track the outer condition and whether any sibling branch matched.
        let mut stack = Vec::new();
        let mut active = true;
        for &line in &lines[1..] {
            let argument = |name: &str| line.strip_prefix(name).and_then(|x| x.strip_suffix(')'));
            if let Some(v) = argument("#if(") {
                let matched = condition(v, p, &ty)?;
                stack.push((active, matched));
                active &= matched
            } else if let Some(v) = argument("#elseif(") {
                let (parent, matched) = stack.last_mut().ok_or(error)?;
                active = *parent && !*matched && condition(v, p, &ty)?;
                *matched |= active
            } else if line == "#else" {
                let (parent, matched) = stack.last_mut().ok_or(error)?;
                active = *parent && !*matched;
                *matched = true
            } else if line == "#end" {
                active = stack.pop().ok_or(error)?.0
            } else if let Some(v) = argument("#set(") {
                let (key, rhs) = v.split_once('=').ok_or(error)?;
                match key.trim() {
                    "$defaultValue" => {
                        if active {
                            value = literal(rhs)?
                        }
                    }
                    "$parameterType"
                        if rhs.trim()
                            == "${method.parameterList.parameters[0].getType().canonicalText}" => {}
                    _ => return Err(error.into()),
                }
            } else if line.starts_with('#') {
                return Err(error.into());
            } else if active {
                let rendered = line
                    .replace("$variableName", variable)
                    .replace("$theClass.name", base(class))
                    .replace("$className", base(class))
                    .replace("${method.name}", &p.set)
                    .replace("$method.name", &p.set)
                    .replace("$parameterType", &ty)
                    .replace("${defaultValue}", &value)
                    .replace("$defaultValue", &value);
                size += rendered.len();
                if size > 200_000 {
                    return Err("The generated template is too long.".into());
                }
                out.push(rendered)
            }
        }
        if !stack.is_empty() {
            return Err("Close each #if in the template with #end.".into());
        }
    }
    Ok(out.join("\n"))
}
