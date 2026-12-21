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

fn strip_list_marker(text: &str) -> Option<&str> {
    let mut chars = text.chars();
    let first = chars.next()?;
    let rest = chars.as_str();
    if matches!(first, '-' | '*' | '+') {
        return (rest.is_empty() || rest.starts_with(char::is_whitespace)).then_some(rest);
    }
    if first.is_ascii_digit() {
        let digits = text.chars().take_while(|ch| ch.is_ascii_digit()).count();
        let after = &text[digits..];
        let after = after.strip_prefix('.').or_else(|| after.strip_prefix(')'))?;
        if after.is_empty() || after.starts_with(char::is_whitespace) {
            return Some(after);
        }
    }
    None
}

fn strip_checkbox(text: &str) -> Option<&str> {
    let rest = text.strip_prefix('[')?;
    let close = rest.find(']')?;
    let mark = rest[..close].trim();
    if mark.is_empty() || mark.eq_ignore_ascii_case("x") {
        Some(&rest[close + 1..])
    } else {
        None
    }
}

/// Text left after removing blockquote, list, and task-checkbox markers.
fn item_text(line: &str) -> &str {
    let trimmed = line.trim();
    let trimmed = match trimmed.strip_prefix('>') {
        Some(rest) => rest.trim_start(),
        None => trimmed,
    };
    let after_marker = strip_list_marker(trimmed).unwrap_or(trimmed).trim_start();
    strip_checkbox(after_marker).unwrap_or(after_marker).trim()
}

/// False for blank lines and empty list/checkbox items such as `1. `, `-`, or `- [ ]`.
fn is_placeholder_line(line: &str) -> bool {
    !line.trim().is_empty() && item_text(line).is_empty()
}

/// True when the configured heading exists and has at least one line with real text under it.
pub fn section_has_content(content: &str, heading: &str) -> bool {
    let lines: Vec<&str> = content.lines().collect();
    let Some(heading_index) = find_heading_index(&lines, heading) else {
        return false;
    };
    let end = section_end(&lines, heading_index, heading);
    lines[heading_index + 1..end]
        .iter()
        .any(|line| !item_text(line).is_empty())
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

/// The non-empty numbered items under the configured heading, without their numbers.
pub fn read_entries(content: &str, heading: &str) -> Vec<String> {
    let lines: Vec<&str> = content.lines().collect();
    let Some(heading_index) = find_heading_index(&lines, heading) else {
        return Vec::new();
    };
    let end = section_end(&lines, heading_index, heading);
    lines[heading_index + 1..end]
        .iter()
        .filter_map(|line| match_numbered_item(line))
        .map(|(_, rest)| rest.trim().to_owned())
        .filter(|rest| !rest.is_empty())
        .collect()
}

/// Appends entries after the numbered items already under the configured heading.
pub fn append_entries(content: &str, heading: &str, entries: &[String]) -> String {
    let mut all = read_entries(content, heading);
    all.extend(entries.iter().cloned());
    replace_entries(content, heading, &all)
}

/// Rewrites the numbered list under the configured heading as `N. text` items,
/// preserving every other line of the section. Adds the heading when missing,
/// unless there is nothing to write.
pub fn replace_entries(content: &str, heading: &str, entries: &[String]) -> String {
    let cleaned: Vec<String> = entries
        .iter()
        .map(|entry| entry.trim().to_owned())
        .filter(|entry| !entry.is_empty())
        .collect();
    let lines: Vec<&str> = content.lines().collect();
    let heading_index = find_heading_index(&lines, heading);
    if cleaned.is_empty() && heading_index.is_none() {
        return content.to_owned();
    }
    // An emptied list goes back to the template's `1. ` placeholder.
    let new_lines: Vec<String> = if cleaned.is_empty() {
        vec!["1. ".to_owned()]
    } else {
        cleaned
            .iter()
            .enumerate()
            .map(|(offset, entry)| format!("{}. {entry}", offset + 1))
            .collect()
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
        for line in new_lines {
            output.push_str(&line);
            output.push('\n');
        }
        return output;
    };
    let end = section_end(&lines, heading_index, heading);

    // The list goes where the old one started, else after the section's last text line.
    let mut kept: Vec<String> = Vec::new();
    let mut list_at: Option<usize> = None;
    for line in &lines[heading_index + 1..end] {
        if is_placeholder_line(line) || match_numbered_item(line).is_some() {
            list_at.get_or_insert(kept.len());
        } else {
            kept.push((*line).to_owned());
        }
    }
    let insert_at = list_at.unwrap_or_else(|| {
        kept.iter()
            .rposition(|line| !line.trim().is_empty())
            .map_or(0, |index| index + 1)
    });
    kept.splice(insert_at..insert_at, new_lines);

    let mut rebuilt: Vec<String> = Vec::new();
    rebuilt.extend(lines[..=heading_index].iter().map(|line| (*line).to_owned()));
    rebuilt.extend(kept);
    rebuilt.extend(lines[end..].iter().map(|line| (*line).to_owned()));

    let mut output = rebuilt.join("\n");
    output.push('\n');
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
    fn empty_items_are_not_content() {
        for item in [
            "1.",
            "1. ",
            "2) ",
            "-",
            "*",
            "+",
            "- [ ]",
            "- [ ] ",
            "* [ ]",
            "+ [ ]",
            "- [x]",
            "- [X]",
            "1. [ ]",
            "1. [x]",
        ] {
            let note = format!("{HEADING}\n{item}\n\n---\n## Next\n");
            assert!(
                !section_has_content(&note, HEADING),
                "empty item counted as content: {item:?}"
            );
        }
    }

    #[test]
    fn items_with_text_are_content() {
        for item in [
            "1. shipped it",
            "- real note",
            "- [ ] planned task",
            "- [x] done task",
            "1) finished thing",
        ] {
            let note = format!("{HEADING}\n{item}\n\n---\n## Next\n");
            assert!(
                section_has_content(&note, HEADING),
                "real text ignored: {item:?}"
            );
        }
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

    #[test]
    fn reads_existing_entries_without_placeholders() {
        let note = format!("{HEADING}\n1. first\n2. second\n3. \n\n---\n## Next\n1. other\n");
        assert_eq!(read_entries(&note, HEADING), vec!["first", "second"]);
    }

    #[test]
    fn replace_rewrites_the_list_and_keeps_other_lines() {
        let note = format!("{HEADING}\nnote\n1. first\n2. second\n\n---\n## Next\n");
        let updated = replace_entries(&note, HEADING, &["first edited".into(), "third".into()]);
        let expected = format!("{HEADING}\nnote\n1. first edited\n2. third\n\n---\n## Next\n");
        assert_eq!(updated, expected);
    }

    #[test]
    fn replace_with_nothing_restores_the_placeholder() {
        let note = format!("{HEADING}\n1. first\n2. second\n\n---\n");
        let updated = replace_entries(&note, HEADING, &[]);
        assert_eq!(updated, format!("{HEADING}\n1. \n\n---\n"));
        assert!(!section_has_content(&updated, HEADING));
    }
}
