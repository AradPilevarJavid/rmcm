use tree_sitter::{Node, Parser};

use crate::{Edit, Replacement, parse, walk};

pub(super) fn is_empty_suite(node: Node) -> bool {
    node.kind() == "block"
        && !node
            .named_children(&mut node.walk())
            .any(|child| child.kind() != "comment")
}

pub(super) fn docstring_edit(source: &str, node: Node) -> Option<Edit> {
    let body = match node.kind() {
        "module" => node,
        "class_definition" | "function_definition" => node.child_by_field_name("body")?,
        _ => return None,
    };
    let mut cursor = body.walk();
    let mut statements = body
        .named_children(&mut cursor)
        .filter(|child| child.kind() != "comment");
    let first = statements.next()?;
    let value = first.named_child(0)?;
    // An unparenthesized tuple can start with a string, but the statement
    // also spans its comma and any other elements.
    if first.kind() != "expression_statement"
        || first.byte_range() != value.byte_range()
        || !is_string_expression(value, source)
    {
        return None;
    }

    let mut range = first.byte_range();
    if node != body && statements.next().is_none() {
        // A function or class suite must have at least one statement.
        return Some(Edit::new(range, Replacement::Text("pass")));
    }
    let start_of_line = line_start(source, range.start);
    let end_of_line = source[range.end..]
        .find('\n')
        .map_or(source.len(), |i| range.end + i + 1);
    let trailing = source[range.end..end_of_line].trim();
    if source[start_of_line..range.start].trim().is_empty()
        && (trailing.is_empty() || trailing.starts_with('#'))
    {
        range = start_of_line..end_of_line;
    } else {
        // Remove the separator after a docstring in a same-line suite.
        let after = &source[range.end..];
        let trimmed = after.trim_start_matches([' ', '\t']);
        let rest = trimmed
            .strip_prefix(';')
            .map_or(trimmed, |rest| rest.trim_start_matches([' ', '\t']));
        range.end += after.len() - rest.len();
    }
    Some(Edit::new(range, Replacement::Text("")))
}

/// Python treats ordinary text literals as docstrings, but not byte or f-strings.
fn is_string_expression(mut node: Node, source: &str) -> bool {
    while node.kind() == "parenthesized_expression" {
        let mut cursor = node.walk();
        let Some(child) = node
            .named_children(&mut cursor)
            .find(|child| child.kind() != "comment")
        else {
            return false;
        };
        node = child;
    }
    match node.kind() {
        "string" => is_text_literal(node, source),
        "concatenated_string" => {
            let mut cursor = node.walk();
            node.named_children(&mut cursor)
                .filter(|child| child.kind() != "comment")
                .all(|child| is_text_literal(child, source))
        }
        _ => false,
    }
}

fn is_text_literal(node: Node, source: &str) -> bool {
    if node.kind() != "string" {
        return false;
    }
    source[node.byte_range()]
        .split(['\'', '"'])
        .next()
        .is_some_and(|prefix| !prefix.contains(['f', 'F', 'b', 'B', 't', 'T']))
}

fn line_start(source: &str, offset: usize) -> usize {
    source[..offset].rfind('\n').map_or(0, |index| index + 1)
}

pub(super) fn is_protected_comment(source: &str, comment: Node) -> bool {
    let row = comment.start_position().row;
    let text = &source[comment.byte_range()];
    if row == 0 && text.starts_with("#!") {
        return true;
    }
    row <= 1
        && source[line_start(source, comment.start_byte())..comment.start_byte()]
            .bytes()
            .all(|byte| matches!(byte, b' ' | b'\t' | b'\x0c'))
        && text.match_indices("coding").any(|(index, word)| {
            let suffix = &text[index + word.len()..];
            suffix.strip_prefix([':', '=']).is_some_and(|suffix| {
                suffix
                    .trim_start_matches([' ', '\t'])
                    .starts_with(|c: char| {
                        c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.')
                    })
            })
        })
}

pub(super) fn normalize(parser: &mut Parser, source: &str) -> Result<String, String> {
    // Edits can change row numbers. Parse the edited text to find the lines
    // where trimming trailing whitespace could change a string literal.
    let tree = parse(parser, source)?;
    let mut protected = vec![false; tree.root_node().end_position().row + 1];
    walk(tree.root_node(), |node| {
        if node.kind() != "string" {
            return true;
        }
        let start = node.start_position().row;
        let end = node.end_position().row;
        if start != end {
            protected[start..=end].fill(true);
        }
        false
    });

    let mut lines = Vec::new();
    let mut previous_blank = false;
    for (row, line) in source.split('\n').enumerate() {
        if protected.get(row) == Some(&true) {
            lines.push(line);
            previous_blank = false;
        } else {
            let line = line.trim_end();
            if !line.is_empty() || !previous_blank {
                lines.push(line);
            }
            previous_blank = line.is_empty();
        }
    }
    Ok(format!("{}\n", lines.join("\n").trim_matches('\n')))
}
