//! Prompt template variables (spec 0026): `{{name}}` and `{{name:default}}`.

/// One variable occurrence's name and default.
fn parse_token(inner: &str) -> Option<(String, Option<String>)> {
    let (name, default) = match inner.split_once(':') {
        Some((n, d)) => (n.trim(), Some(d.to_owned())),
        None => (inner.trim(), None),
    };
    let ok = !name.is_empty()
        && name.len() <= 40
        && name
            .chars()
            .all(|c| c.is_alphanumeric() || c == '_' || c == '-');
    ok.then(|| (name.to_owned(), default))
}

/// Every `{{…}}` in the body: (start, end, name, default).
fn tokens(body: &str) -> Vec<(usize, usize, String, Option<String>)> {
    let mut out = Vec::new();
    let mut from = 0;
    while let Some(open) = body[from..].find("{{").map(|i| from + i) {
        let Some(close) = body[open + 2..].find("}}").map(|i| open + 2 + i) else {
            break;
        };
        if let Some((name, default)) = parse_token(&body[open + 2..close]) {
            out.push((open, close + 2, name, default));
        }
        from = close + 2;
    }
    out
}

/// The variable names, in order of first use.
pub fn variables(body: &str) -> Vec<String> {
    let mut names: Vec<String> = Vec::new();
    for (_, _, name, _) in tokens(body) {
        if !names.contains(&name) {
            names.push(name);
        }
    }
    names
}

/// The body with every variable filled from `values` or its default.
/// Errors with the first variable that has neither.
pub fn fill(body: &str, values: &dyn Fn(&str) -> Option<String>) -> Result<String, String> {
    let mut out = String::with_capacity(body.len());
    let mut last = 0;
    for (start, end, name, default) in tokens(body) {
        out.push_str(&body[last..start]);
        let value = values(&name)
            .filter(|v| !v.is_empty())
            .or(default)
            .ok_or_else(|| name.clone())?;
        out.push_str(&value);
        last = end;
    }
    out.push_str(&body[last..]);
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn variables_should_parse_with_defaults() {
        let body = "Fix {{bug}} in {{file:src/main.rs}} then {{bug}} again {{not valid!}}";
        assert_eq!(variables(body), ["bug", "file"]);
        let filled = fill(body, &|n| (n == "bug").then(|| "the crash".to_owned())).unwrap();
        assert_eq!(
            filled,
            "Fix the crash in src/main.rs then the crash again {{not valid!}}"
        );
        assert_eq!(fill("{{x}}", &|_| None), Err("x".to_owned()));
    }
}
