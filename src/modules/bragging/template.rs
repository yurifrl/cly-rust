use std::sync::LazyLock;

use regex::Regex;

use super::date::{format_moment, parse_title_date, TargetDate};

static DATE_NOW_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?s)<%\s*tp\.date\.now\((.*?)\)\s*%>").expect("valid date.now regex")
});
static FILE_TITLE_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?s)<%\s*tp\.file\.title\s*%>").expect("valid file.title regex")
});

fn strip_quotes(value: &str) -> String {
    let trimmed = value.trim();
    if trimmed.len() >= 2 {
        let bytes = trimmed.as_bytes();
        let first = bytes[0];
        let last = bytes[bytes.len() - 1];
        if (first == b'"' && last == b'"') || (first == b'\'' && last == b'\'') {
            return trimmed[1..trimmed.len() - 1].to_owned();
        }
    }
    trimmed.to_owned()
}

fn split_arguments(raw: &str) -> Vec<String> {
    let mut args = Vec::new();
    let mut current = String::new();
    let mut quote: Option<char> = None;
    for ch in raw.chars() {
        if let Some(q) = quote {
            current.push(ch);
            if ch == q {
                quote = None;
            }
        } else if ch == '"' || ch == '\'' {
            quote = Some(ch);
            current.push(ch);
        } else if ch == ',' {
            args.push(current.trim().to_owned());
            current.clear();
        } else {
            current.push(ch);
        }
    }
    args.push(current.trim().to_owned());
    args
}

pub fn render_template(template: &str, title: &str, target: TargetDate) -> String {
    let mut output = String::new();
    let mut last = 0;

    for captures in DATE_NOW_RE.captures_iter(template) {
        let Some(full) = captures.get(0) else {
            continue;
        };
        output.push_str(&template[last..full.start()]);
        let raw_args = captures.get(1).map(|m| m.as_str()).unwrap_or("");
        let args = split_arguments(raw_args);

        let format = args
            .first()
            .map(|arg| strip_quotes(arg))
            .filter(|arg| !arg.is_empty())
            .unwrap_or_else(|| "YYYY-MM-DD".to_owned());
        let offset: i64 = args
            .get(1)
            .map(|arg| strip_quotes(arg))
            .and_then(|arg| arg.trim().parse::<i64>().ok())
            .unwrap_or(0);
        let base = match args.get(2) {
            Some(third)
                if third.contains("tp.file.title")
                    || third.trim_start().starts_with('"')
                    || third.trim_start().starts_with('\'') =>
            {
                parse_title_date(title).unwrap_or(target.date)
            }
            _ => target.date,
        };
        let adjusted = base + chrono::Duration::days(offset);
        output.push_str(&format_moment(&format, adjusted));
        last = full.end();
    }
    output.push_str(&template[last..]);

    FILE_TITLE_RE.replace_all(&output, title).into_owned()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn renders_daily_template_links() {
        let target = TargetDate::from_override(Some("2026-12-20"));
        let template = "← [[<% tp.date.now(\"YYYY-MM-DD\", -1, tp.file.title, \"YYYY-MM-DD\") %>|Yesterday]] | [[<% tp.date.now(\"YYYY-MM-DD\", 1, tp.file.title, \"YYYY-MM-DD\") %>|Tomorrow]] →\n<% tp.file.title %>";
        let rendered = render_template(template, "2026-12-20", target);
        assert_eq!(
            rendered,
            "← [[2026-12-19|Yesterday]] | [[2026-12-21|Tomorrow]] →\n2026-12-20"
        );
    }
}
