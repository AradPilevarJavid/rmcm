//! Tree-sitter based comment removal for Python, C, CSS, and Rust.

mod python;

use std::{ops::Range, path::Path};
use tree_sitter::{Language, Node, Parser, Tree};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum SourceLanguage {
    #[default]
    Python,
    C,
    Css,
    Rust,
}

impl SourceLanguage {
    pub fn from_name(name: &str) -> Option<Self> {
        match name {
            "python" => Some(Self::Python),
            "c" => Some(Self::C),
            "css" => Some(Self::Css),
            "rust" => Some(Self::Rust),
            _ => None,
        }
    }

    pub fn for_path(path: &Path) -> Option<Self> {
        match path.extension()?.to_str()?.to_ascii_lowercase().as_str() {
            "py" | "pyw" => Some(Self::Python),
            "c" | "h" => Some(Self::C),
            "css" => Some(Self::Css),
            "rs" => Some(Self::Rust),
            _ => None,
        }
    }

    fn grammar(self) -> Language {
        let grammar = match self {
            Self::Python => tree_sitter_python::LANGUAGE,
            Self::C => tree_sitter_c::LANGUAGE,
            Self::Css => tree_sitter_css::LANGUAGE,
            Self::Rust => tree_sitter_rust::LANGUAGE,
        };
        Language::new(grammar)
    }
}

/// Remove comments from UTF-8 source. Python docstrings are also removed.
pub fn clean_source(source: &str, language: SourceLanguage) -> Result<String, String> {
    let mut parser = Parser::new();
    parser
        .set_language(&language.grammar())
        .map_err(|error| error.to_string())?;
    let tree = parse(&mut parser, source)?;
    let root = tree.root_node();
    if language == SourceLanguage::Python && root.has_error() {
        return Err("invalid syntax".to_string());
    }

    let mut edits = Vec::new();
    let mut empty_suite = false;
    walk(root, |node| {
        // CSS's separate js_comment node is deliberately not a CSS comment.
        if matches!(node.kind(), "comment" | "line_comment" | "block_comment") {
            let replacement = if language == SourceLanguage::Python {
                if python::is_protected_comment(source, node) {
                    return false;
                }
                Replacement::Text("")
            } else {
                Replacement::Whitespace
            };
            edits.push(Edit::new(node.byte_range(), replacement));
            // For Rust, the outer comment already includes any nested nodes.
            return false;
        }
        if language == SourceLanguage::Python {
            if python::is_empty_suite(node) {
                empty_suite = true;
            }
            if let Some(edit) = python::docstring_edit(source, node) {
                edits.push(edit);
            }
        }
        true
    });
    if empty_suite {
        return Err("invalid syntax: expected a statement in the suite".to_string());
    }

    let edited = apply_edits(source, edits);
    if language == SourceLanguage::Python {
        python::normalize(&mut parser, &edited)
    } else {
        Ok(edited)
    }
}

fn parse(parser: &mut Parser, source: &str) -> Result<Tree, String> {
    parser
        .parse(source, None)
        .ok_or_else(|| "failed to parse source".to_string())
}

/// Visit nodes in source order, descending into children only when requested.
fn walk(root: Node, mut visit: impl FnMut(Node) -> bool) {
    let mut cursor = root.walk();
    loop {
        if visit(cursor.node()) && cursor.goto_first_child() {
            continue;
        }
        while !cursor.goto_next_sibling() {
            if !cursor.goto_parent() {
                return;
            }
        }
    }
}

struct Edit {
    range: Range<usize>,
    replacement: Replacement,
}

enum Replacement {
    Text(&'static str),
    Whitespace,
}

impl Edit {
    fn new(range: Range<usize>, replacement: Replacement) -> Self {
        Self { range, replacement }
    }
}

fn apply_edits(source: &str, mut edits: Vec<Edit>) -> String {
    edits.sort_by_key(|edit| (edit.range.start, std::cmp::Reverse(edit.range.end)));
    let mut result = String::with_capacity(source.len());
    let mut cursor = 0;
    for Edit { range, replacement } in edits {
        if range.start < cursor {
            // A removed Python docstring may also contain a comment node.
            debug_assert!(range.end <= cursor);
            continue;
        }
        result.push_str(&source[cursor..range.start]);
        match replacement {
            Replacement::Text(text) => result.push_str(text),
            Replacement::Whitespace => {
                result.extend(source[range.clone()].chars().map(|ch| match ch {
                    '\n' | '\r' | '\t' => ch,
                    _ => ' ',
                }))
            }
        }
        cursor = range.end;
    }
    result.push_str(&source[cursor..]);
    result
}

#[cfg(test)]
mod cleaner_tests;
