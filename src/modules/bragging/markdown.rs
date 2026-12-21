use regex::Regex;
use std::sync::LazyLock;

static NUMBERED_ITEM_RE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^\s*(\d+)\.\s?(.*)$").expect("valid numbered item regex"));

fn normalize_heading(line: &str) -> String {
    line.replace('\u{fe0f}', "").trim().to_lowercase()
}

fn heading_level(line: &str) -> Option<usize> {
    let trimmed = line.trim_start();
    let hashes = trimmed.chars().take_while(|ch| *ch == '#').count();
    if hashes == 0 {
        return None;
    }
    let rest = &trimmed[hashes..];
    if rest.starts_with(' ') || rest.is_empty() {
        Some(hashes)
    } else {
        None
    }
}

pub fn is_accomplishments_heading(line: &str, configured_heading: &str) -> bool {
    let normalized_line = normalize_heading(line);
    let normalized_config = normalize_heading(configured_heading);
    if normalized_line == normalized_config {
        return true;
    }
    if normalized_config.contains("accomplishments") && normalized_line.starts_with("## ") {
        normalized_line.contains("accomplishments") && normalized_line.contains("bragging")
    } else {
        false
    }
}

fn section_heading_level(heading: &str) -> usize {
    heading_level(heading).unwrap_or(2)
}

fn find_heading_index(lines: &[&str], heading: &str) -> Option<usize> {
    lines
        .iter()
        .position(|line| is_accomplishments_heading(line, heading))
}

fn section_end(lines: &[&str], heading_index: usize, heading: &str) -> usize {
    let configured_level = section_heading_level(heading);
    let mut end = lines.len();
    for (index, line) in lines.iter().enumerate().skip(heading_index + 1) {
        if line.trim() == "---" {
            end = index;
            break;
        }
        if let Some(level) = heading_level(line) {
            if level <= configured_level {
                end = index;
                break;
            }
        }
    }
    end
}

fn match_numbered_item(line: &str) -> Option<(usize, &str)> {
    let captures = NUMBERED_ITEM_RE.captures(line)?;
    let number = captures.get(1)?.as_str().parse::<usize>().ok()?;
    let rest = captures.get(2).map(|m| m.as_str()).unwrap_or("");
    Some((number, rest))
}

fn is_placeholder_line(line: &str) -> bool {
    let trimmed = line.trim();
    if trimmed.is_empty() {
        return false;
    }
    if let Some((_, rest)) = match_numbered_item(line) {
        if rest.trim().is_empty() {
            return true;
        }
    }
    matches!(trimmed, "-" | "*" | "+" | "1." | "- [ ]" | "* [ ]")
}

/// True when the configured heading exists and has at least one meaningful line under it.
pub fn section_has_content(content: &str, heading: &str) -> bool {
    let lines: Vec<&str> = content.lines().collect();
    let Some(heading_index) = find_heading_index(&lines, heading) else {
        return false;
    };
    let end = section_end(&lines, heading_index, heading);
    for line in &lines[heading_index + 1..end] {
        let trimmed = line.trim();
        if trimmed.is_empty() || trimmed == "---" || is_placeholder_line(line) {
            continue;
        }
        return true;
    }
    false
}

/// Adds the configured heading with a numbered placeholder if it is missing.
pub fn ensure_heading(content: &str, heading: &str) -> String {
    if find_heading_index(&content.lines().collect::<Vec<_>>(), heading).is_some() {
        return content.to_owned();
    }
    let mut output = content.to_owned();
    if !output.is_empty() && !output.ends_with('\n') {
        output.push('\n');
    }
    if !output.is_empty() {
        output.push('\n');
    }
    output.push_str(heading.trim());
    output.push_str("\n1. \n");
    output
}

/// Appends entries as `N. text` items under the configured heading, replacing only
/// empty numbered placeholders and preserving any existing content.
pub fn append_entries(content: &str, heading: &str, entries: &[String]) -> String {
    let cleaned: Vec<String> = entries
        .iter()
        .map(|entry| entry.trim().to_owned())
        .filter(|entry| !entry.is_empty())
        .collect();
    if cleaned.is_empty() {
        return content.to_owned();
    }

    let lines: Vec<String> = content.lines().map(str::to_owned).collect();
    let had_trailing_newline = content.ends_with('\n');

    let heading_index = {
        let refs: Vec<&str> = lines.iter().map(String::as_str).collect();
        find_heading_index(&refs, heading)
    };

    let Some(heading_index) = heading_index else {
        let mut output = content.to_owned();
        if !output.is_empty() && !output.ends_with('\n') {
            output.push('\n');
        }
        if !output.is_empty() {
            output.push('\n');
        }
        output.push_str(heading.trim());
        output.push('\n');
        for (offset, entry) in cleaned.iter().enumerate() {
            output.push_str(&format!("{}. {entry}\n", offset + 1));
        }
        return output;
    };

    let end = {
        let refs: Vec<&str> = lines.iter().map(String::as_str).collect();
        section_end(&refs, heading_index, heading)
    };

    let mut max_number = 0usize;
    let mut kept_section: Vec<String> = Vec::new();
    for line in &lines[heading_index + 1..end] {
        if is_placeholder_line(line) {
            continue;
        }
        if let Some((number, rest)) = match_numbered_item(line) {
            if !rest.trim().is_empty() {
                max_number = max_number.max(number);
            }
        }
        kept_section.push(line.clone());
    }

    let mut insert_at = 0usize;
    for (index, line) in kept_section.iter().enumerate() {
        if !line.trim().is_empty() {
            insert_at = index + 1;
        }
    }
    let new_lines: Vec<String> = cleaned
        .iter()
        .enumerate()
        .map(|(offset, entry)| format!("{}. {entry}", max_number + 1 + offset))
        .collect();
    kept_section.splice(insert_at..insert_at, new_lines);

    let mut rebuilt: Vec<String> = Vec::new();
    rebuilt.extend(lines[..=heading_index].iter().cloned());
    rebuilt.extend(kept_section);
    rebuilt.extend(lines[end..].iter().cloned());

    let mut output = rebuilt.join("\n");
    if had_trailing_newline || !output.is_empty() {
        output.push('\n');
    }
    output
}

#[cfg(test)]
mod tests {
    use super::*;

    const HEADING: &str = "## 🌤 Accomplishments (Bragging)";

    #[test]
    fn placeholder_is_not_content() {
        let note = format!("{HEADING}\n1. \n\n---\n");
        assert!(!section_has_content(&note, HEADING));
    }

    #[test]
    fn existing_item_counts_as_content() {
        let note = format!("{HEADING}\n1. shipped it\n\n---\n");
        assert!(section_has_content(&note, HEADING));
    }

    #[test]
    fn appends_after_existing_items_and_replaces_placeholder() {
        let note = format!("{HEADING}\n1. first\n2. \n\n---\n## Next\n");
        let updated = append_entries(&note, HEADING, &["second".into(), "third".into()]);
        let expected = format!("{HEADING}\n1. first\n2. second\n3. third\n\n---\n## Next\n");
        assert_eq!(updated, expected);
    }

    #[test]
    fn inserts_heading_and_entries_when_missing() {
        let updated = append_entries("# Other\n", HEADING, &["done".into()]);
        assert!(updated.contains(HEADING));
        assert!(updated.contains("1. done"));
    }
}
