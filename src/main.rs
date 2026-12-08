use std::fs;
use std::fs::OpenOptions;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::process;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

use tree_sitter::{Language, Node, Parser};

const HELP: &str = "\
usage: rmcm [-h] (-i INPUT | -a [DIRECTORY]) [-l {python,c,css,rust}]
            [--python] [-c] [--css] [-r] [-o OUTPUT | -O] [-p]

Remove comments from source files (Python is the default).

options:
  -h, --help            show this help message and exit
  -i, --input INPUT     path to input file ('-' for stdin)
  -a, --all [DIRECTORY]
                        recursively remove comments from every supported file
                        under DIRECTORY (default: current directory)
  -l, --language, --lang {python,c,css,rust}
                        source language (default: python)
  --python              select Python (the default)
  -c                    select C-style comments
  --css                 select CSS comments
  -r, --rust            select Rust comments
  -o, --output OUTPUT   path to output file
  -O, --overwrite       overwrite input file
  -p, --print           print output to stdout
";

static TEMP_COUNTER: AtomicU64 = AtomicU64::new(0);

fn language_for(name: &str) -> Option<Language> {
    match name {
        "python" => Some(Language::new(tree_sitter_python::LANGUAGE)),
        "c" => Some(Language::new(tree_sitter_c::LANGUAGE)),
        "css" => Some(Language::new(tree_sitter_css::LANGUAGE)),
        "rust" => Some(Language::new(tree_sitter_rust::LANGUAGE)),
        _ => None,
    }
}

fn language_for_extension(path: &Path) -> Option<&'static str> {
    let extension = path.extension()?.to_str()?.to_ascii_lowercase();
    match extension.as_str() {
        "py" | "pyw" => Some("python"),
        "c" | "h" => Some("c"),
        "css" => Some("css"),
        "rs" => Some("rust"),
        _ => None,
    }
}

fn parse(language: &str, source: &str) -> Result<tree_sitter::Tree, String> {
    let grammar =
        language_for(language).ok_or_else(|| format!("unsupported language: {language}"))?;
    let mut parser = Parser::new();
    parser
        .set_language(&grammar)
        .map_err(|error| error.to_string())?;
    parser
        .parse(source, None)
        .ok_or_else(|| "failed to parse source".to_string())
}

fn is_comment(node: Node) -> bool {
    node.kind().contains("comment")
}

/// Collect every comment node in the tree.
fn collect_comments<'a>(node: Node<'a>, comments: &mut Vec<Node<'a>>) {
    if is_comment(node) {
        comments.push(node);
        return;
    }
    let mut cursor = node.walk();
    for child in node.children(&mut cursor) {
        collect_comments(child, comments);
    }
}

/// Blanks out comment bytes while preserving newlines and tabs, matching the
/// whitespace-preserving behavior of the previous hand-written scanners.
fn blank_comments(source: &str, comments: &[Node]) -> String {
    let mut bytes = source.as_bytes().to_vec();
    for comment in comments {
        for byte in &mut bytes[comment.start_byte()..comment.end_byte()] {
            if !matches!(*byte, b'\n' | b'\r' | b'\t') {
                *byte = b' ';
            }
        }
    }
    String::from_utf8(bytes).expect("replacing comment bytes with spaces keeps UTF-8 valid")
}

struct DocSpan {
    start: usize,
    end: usize,
    needs_pass: bool,
    owns_line: bool,
}

fn named_children_without_comments<'a>(node: Node<'a>) -> Vec<Node<'a>> {
    let mut cursor = node.walk();
    node.named_children(&mut cursor)
        .filter(|child| !is_comment(*child))
        .collect()
}

/// True for string literals that Python's AST would represent as a `str`
/// constant. f-strings (`JoinedStr`) and byte strings are not docstrings.
fn is_string_literal(node: Node, source: &str) -> bool {
    if node.kind() != "string" {
        return false;
    }
    let text = &source[node.start_byte()..node.end_byte()];
    let prefix_end = text.find(['\'', '"']).unwrap_or(0);
    let prefix = text[..prefix_end].to_ascii_lowercase();
    !prefix.contains(['f', 'b'])
}

fn is_string_expression(node: Node, source: &str) -> bool {
    match node.kind() {
        "string" => is_string_literal(node, source),
        "concatenated_string" => {
            let children = named_children_without_comments(node);
            !children.is_empty()
                && children
                    .iter()
                    .all(|child| is_string_literal(*child, source))
        }
        "parenthesized_expression" => named_children_without_comments(node)
            .first()
            .is_some_and(|child| is_string_expression(*child, source)),
        _ => false,
    }
}

fn line_start(source: &str, offset: usize) -> usize {
    source[..offset].rfind('\n').map_or(0, |index| index + 1)
}

fn line_end(source: &str, offset: usize) -> usize {
    source[offset..]
        .find('\n')
        .map_or(source.len(), |index| offset + index)
}

fn docstring_spans(source: &str, root: Node) -> Vec<DocSpan> {
    fn visit(node: Node, source: &str, spans: &mut Vec<DocSpan>) {
        if matches!(
            node.kind(),
            "module" | "class_definition" | "function_definition"
        ) {
            let body = if node.kind() == "module" {
                Some(node)
            } else {
                node.child_by_field_name("body")
            };
            if let Some(body) = body {
                let statements = named_children_without_comments(body);
                if let Some(first) = statements.first()
                    && first.kind() == "expression_statement"
                    && first
                        .named_child(0)
                        .is_some_and(|expression| is_string_expression(expression, source))
                {
                    let start = first.start_byte();
                    let end = first.end_byte();
                    let needs_pass = node.kind() != "module" && statements.len() == 1;

                    let prefix = &source[line_start(source, start)..start];
                    let remainder_end = line_end(source, end);
                    let remainder = &source[end..remainder_end];
                    let trailing = remainder.trim();
                    let owns_line = prefix.trim().is_empty()
                        && (trailing.is_empty() || trailing.starts_with('#'));

                    spans.push(DocSpan {
                        start,
                        end,
                        needs_pass,
                        owns_line,
                    });
                }
            }
        }

        let mut cursor = node.walk();
        for child in node.children(&mut cursor) {
            visit(child, source, spans);
        }
    }

    let mut spans = Vec::new();
    visit(root, source, &mut spans);
    spans
}

fn extends_coding_cookie(line: &str) -> bool {
    let trimmed = line.trim_start();
    if !trimmed.starts_with('#') {
        return false;
    }
    let Some(index) = trimmed.find("coding").or_else(|| trimmed.find("Coding")) else {
        return false;
    };
    let rest = &trimmed[index + "coding".len()..];
    let Some(rest) = rest.strip_prefix(':').or_else(|| rest.strip_prefix('=')) else {
        return false;
    };
    rest.trim_start()
        .starts_with(|c: char| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.'))
}

fn is_protected_comment(source: &str, line_number: usize, start: usize) -> bool {
    let line = &source[line_start(source, start)..line_end(source, start)];
    if line_number == 1 && line.trim_start().starts_with("#!") {
        return true;
    }
    line_number <= 2 && extends_coding_cookie(line)
}

fn python_clean(source: &str) -> Result<String, String> {
    let tree = parse("python", source)?;
    if tree.root_node().has_error() {
        return Err("invalid syntax".to_string());
    }

    let docstrings = docstring_spans(source, tree.root_node());
    let mut edits: Vec<(usize, usize, Edit)> = Vec::new();

    for span in &docstrings {
        if span.needs_pass {
            edits.push((span.start, span.end, Edit::Replace("pass")));
        } else if span.owns_line {
            let start = line_start(source, span.start);
            let end = match source[span.end..].find('\n') {
                Some(index) => span.end + index + 1,
                None => source.len(),
            };
            edits.push((start, end, Edit::Delete));
        } else {
            // Drop the separator that followed the removed inline docstring.
            let mut end = span.end;
            let bytes = source.as_bytes();
            while end < bytes.len() && matches!(bytes[end], b' ' | b'\t') {
                end += 1;
            }
            if end < bytes.len() && bytes[end] == b';' {
                end += 1;
                while end < bytes.len() && matches!(bytes[end], b' ' | b'\t') {
                    end += 1;
                }
            }
            edits.push((span.start, end, Edit::Delete));
        }
    }

    let mut comments = Vec::new();
    collect_comments(tree.root_node(), &mut comments);
    for comment in comments {
        if !comment.kind().eq("comment") {
            continue;
        }
        let line_number = source[..comment.start_byte()]
            .bytes()
            .filter(|byte| *byte == b'\n')
            .count()
            + 1;
        if is_protected_comment(source, line_number, comment.start_byte()) {
            continue;
        }
        edits.push((comment.start_byte(), comment.end_byte(), Edit::Delete));
    }

    let edited = apply_edits(source, edits);
    Ok(normalize_python(&edited))
}

#[derive(Clone, Copy)]
enum Edit {
    Delete,
    Replace(&'static str),
}

fn apply_edits(source: &str, mut edits: Vec<(usize, usize, Edit)>) -> String {
    edits.sort_by_key(|edit| (edit.0, edit.1));
    let mut result = String::with_capacity(source.len());
    let mut cursor = 0;
    for (start, end, edit) in edits {
        if start < cursor {
            // Overlapping regions (for example a trailing comment on a deleted
            // docstring line) are already covered by the earlier edit.
            continue;
        }
        result.push_str(&source[cursor..start]);
        if let Edit::Replace(text) = edit {
            result.push_str(text);
        }
        cursor = end;
    }
    result.push_str(&source[cursor..]);
    result
}

fn multiline_string_lines(source: &str) -> Result<Vec<usize>, String> {
    let tree = parse("python", source)?;
    let mut lines = Vec::new();
    fn visit(node: Node, lines: &mut Vec<usize>) {
        if matches!(node.kind(), "string" | "concatenated_string") {
            let text_has_newline = node.start_position().row != node.end_position().row;
            if text_has_newline {
                lines.extend(node.start_position().row..=node.end_position().row);
            }
            return;
        }
        let mut cursor = node.walk();
        for child in node.children(&mut cursor) {
            visit(child, lines);
        }
    }
    visit(tree.root_node(), &mut lines);
    Ok(lines)
}

fn normalize_python(source: &str) -> String {
    let protected = multiline_string_lines(source).unwrap_or_default();
    let mut result = Vec::new();
    let mut blank_run = 0;
    for (index, line) in source.split('\n').enumerate() {
        if protected.contains(&index) {
            result.push(line.to_string());
            blank_run = 0;
            continue;
        }
        if line.trim().is_empty() {
            blank_run += 1;
            if blank_run <= 1 {
                result.push(String::new());
            }
        } else {
            blank_run = 0;
            result.push(line.trim_end().to_string());
        }
    }
    let joined = result.join("\n");
    format!("{}\n", joined.trim_matches('\n'))
}

fn clean_source(source: &str, language: &str) -> Result<String, String> {
    if language == "python" {
        return python_clean(source);
    }
    let tree = parse(language, source)?;
    let mut comments = Vec::new();
    collect_comments(tree.root_node(), &mut comments);
    if language == "css" {
        comments
            .retain(|comment| source[comment.start_byte()..comment.end_byte()].starts_with("/*"));
    }
    Ok(blank_comments(source, &comments))
}

struct Options {
    input: Option<String>,
    all: Option<String>,
    language: String,
    output: Option<String>,
    overwrite: bool,
    print: bool,
}

fn usage_error(message: &str) -> i32 {
    eprintln!("rmcm: error: {message}");
    2
}

fn parse_options(args: &[String]) -> Result<Options, String> {
    let mut options = Options {
        input: None,
        all: None,
        language: "python".to_string(),
        output: None,
        overwrite: false,
        print: false,
    };
    let mut index = 0;
    let mut target_seen = false;
    while index < args.len() {
        let arg = &args[index];
        let value = |index: &mut usize| -> Result<String, String> {
            *index += 1;
            args.get(*index)
                .cloned()
                .ok_or_else(|| format!("option {arg} requires a value"))
        };
        match arg.as_str() {
            "-h" | "--help" => {
                print!("{HELP}");
                process::exit(0);
            }
            "-i" | "--input" => {
                if target_seen {
                    return Err("cannot combine -i/--input with -a/--all".to_string());
                }
                target_seen = true;
                options.input = Some(value(&mut index)?);
            }
            "-a" | "--all" => {
                if target_seen {
                    return Err("cannot combine -i/--input with -a/--all".to_string());
                }
                target_seen = true;
                let next = args.get(index + 1);
                if next.is_some_and(|next| !next.starts_with('-')) {
                    index += 1;
                    options.all = next.cloned();
                } else {
                    options.all = Some(".".to_string());
                }
            }
            "-l" | "--language" | "--lang" => {
                options.language = value(&mut index)?;
            }
            "--python" => options.language = "python".to_string(),
            "-c" => options.language = "c".to_string(),
            "--css" => options.language = "css".to_string(),
            "-r" | "--rust" => options.language = "rust".to_string(),
            "-o" | "--output" => {
                if options.overwrite {
                    return Err("-o/--output cannot be combined with -O".to_string());
                }
                options.output = Some(value(&mut index)?);
            }
            "-O" | "--overwrite" => {
                if options.output.is_some() {
                    return Err("-o/--output cannot be combined with -O".to_string());
                }
                options.overwrite = true;
            }
            "-p" | "--print" => options.print = true,
            _ => return Err(format!("unrecognized option: {arg}")),
        }
        index += 1;
    }

    if options.input.is_none() && options.all.is_none() {
        return Err("one of -i/--input or -a/--all is required".to_string());
    }
    if options.all.is_some() && (options.print || options.overwrite || options.output.is_some()) {
        return Err("-a/--all cannot be combined with -p, -O or -o".to_string());
    }
    if !matches!(options.language.as_str(), "python" | "c" | "css" | "rust") {
        return Err(format!("unsupported language: {}", options.language));
    }
    Ok(options)
}

fn read_source(path: &str) -> Result<String, String> {
    if path == "-" {
        let mut source = String::new();
        std::io::stdin()
            .read_to_string(&mut source)
            .map_err(|error| error.to_string())?;
        return Ok(source);
    }
    fs::read_to_string(path).map_err(|error| error.to_string())
}

fn write_atomic(path: &str, text: &str) -> Result<(), String> {
    let requested = PathBuf::from(path);
    let target = match fs::symlink_metadata(&requested) {
        Ok(metadata) if metadata.file_type().is_symlink() => {
            fs::canonicalize(&requested).map_err(|error| error.to_string())?
        }
        Ok(_) => requested,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => requested,
        Err(error) => return Err(error.to_string()),
    };
    let directory = target.parent().unwrap_or_else(|| Path::new("."));
    let name = target
        .file_name()
        .and_then(|name| name.to_str())
        .unwrap_or("output");
    let stamp = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |duration| duration.as_nanos());
    let permissions = match fs::metadata(&target) {
        Ok(metadata) => Some(metadata.permissions()),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => None,
        Err(error) => return Err(error.to_string()),
    };
    let (temporary, mut file) = loop {
        let counter = TEMP_COUNTER.fetch_add(1, Ordering::Relaxed);
        let temporary = directory.join(format!(
            ".{name}.rmcm-{}-{stamp}-{counter}.tmp",
            process::id()
        ));
        match OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&temporary)
        {
            Ok(file) => break (temporary, file),
            Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => continue,
            Err(error) => return Err(error.to_string()),
        }
    };
    let result = (|| {
        file.write_all(text.as_bytes())
            .map_err(|error| error.to_string())?;
        drop(file);
        if let Some(permissions) = permissions {
            fs::set_permissions(&temporary, permissions).map_err(|error| error.to_string())?;
        }
        fs::rename(&temporary, &target).map_err(|error| error.to_string())
    })();
    if result.is_err() {
        let _ = fs::remove_file(&temporary);
    }
    result
}

fn clean_directory(directory: &str) -> (usize, Vec<(PathBuf, String)>) {
    fn walk(directory: &Path, cleaned: &mut usize, failures: &mut Vec<(PathBuf, String)>) {
        let entries = match fs::read_dir(directory) {
            Ok(entries) => entries,
            Err(error) => {
                failures.push((directory.to_path_buf(), error.to_string()));
                return;
            }
        };
        let mut paths = Vec::new();
        for entry in entries {
            match entry {
                Ok(entry) => paths.push(entry.path()),
                Err(error) => failures.push((directory.to_path_buf(), error.to_string())),
            }
        }
        paths.sort();
        for path in paths {
            let metadata = match fs::symlink_metadata(&path) {
                Ok(metadata) => metadata,
                Err(error) => {
                    failures.push((path, error.to_string()));
                    continue;
                }
            };
            if metadata.file_type().is_symlink() {
                continue;
            }
            if metadata.is_dir() {
                let name = path
                    .file_name()
                    .and_then(|name| name.to_str())
                    .unwrap_or("");
                if name.starts_with('.') || matches!(name, "__pycache__" | "node_modules") {
                    continue;
                }
                walk(&path, cleaned, failures);
            } else if metadata.is_file() {
                let Some(language) = language_for_extension(&path) else {
                    continue;
                };
                let display = path.to_string_lossy().into_owned();
                let result = read_source(&display).and_then(|source| {
                    let cleaned_source = clean_source(&source, language)?;
                    write_atomic(&display, &cleaned_source)
                });
                match result {
                    Ok(()) => {
                        *cleaned += 1;
                        println!("Cleaned {display}");
                    }
                    Err(error) => failures.push((path, error)),
                }
            }
        }
    }

    let mut cleaned = 0;
    let mut failures = Vec::new();
    walk(Path::new(directory), &mut cleaned, &mut failures);
    (cleaned, failures)
}

fn run(args: &[String]) -> i32 {
    let options = match parse_options(args) {
        Ok(options) => options,
        Err(message) => return usage_error(&message),
    };

    if let Some(directory) = &options.all {
        if !Path::new(directory).is_dir() {
            return usage_error(&format!("not a directory: {directory}"));
        }
        let (cleaned, failures) = clean_directory(directory);
        for (path, error) in &failures {
            eprintln!("rmcm: failed to process {}: {error}", path.display());
        }
        println!("Cleaned {cleaned} file(s)");
        if !failures.is_empty() {
            eprintln!("Failed on {} file(s)", failures.len());
            return 1;
        }
        return 0;
    }

    let input = options.input.as_deref().unwrap_or("-");
    if !options.print && !options.overwrite && options.output.is_none() {
        return usage_error("select an output with -p, -O or -o {filepath}");
    }
    if options.overwrite && input == "-" {
        return usage_error("cannot overwrite stdin");
    }

    let output_path = if options.overwrite {
        Some(input.to_string())
    } else {
        options.output.clone()
    };

    let source = match read_source(input) {
        Ok(source) => source,
        Err(error) => {
            eprintln!("rmcm: failed to process {input}: {error}");
            return 1;
        }
    };
    let cleaned = match clean_source(&source, &options.language) {
        Ok(cleaned) => cleaned,
        Err(error) => {
            eprintln!("rmcm: failed to process {input}: {error}");
            return 1;
        }
    };

    if let Some(path) = &output_path {
        if let Err(error) = write_atomic(path, &cleaned) {
            eprintln!("rmcm: failed to write {path}: {error}");
            return 1;
        }
        println!("Wrote cleaned file to {path}");
    }

    if options.print {
        print!("{cleaned}");
    }
    0
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    process::exit(run(&args));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn removes_docstrings_in_all_supported_scopes() {
        let source = r#""""module"""
class Example:
    r"""class"""

    def method(self):
        'method'
        return 1

async def other():
    """async"""
    return 2
"#;
        assert_eq!(
            clean_source(source, "python").unwrap(),
            "class Example:\n\n    def method(self):\n        return 1\n\nasync def other():\n    return 2\n"
        );
    }

    #[test]
    fn preserves_non_docstring_strings() {
        let source = r#"value = """assigned"""
"""not a docstring"""
items = [
    """item""",
]
def function():
    f"""not a docstring {1}"""
    if True:
        """not a docstring"""
"#;
        assert_eq!(clean_source(source, "python").unwrap(), source);
    }

    #[test]
    fn removes_multiline_and_parenthesized_docstrings() {
        let source = "def function():\n    (\n        \"\"\"first line\n        second line\"\"\"\n    )\n    return 1\n";
        assert_eq!(
            clean_source(source, "python").unwrap(),
            "def function():\n    return 1\n"
        );
    }

    #[test]
    fn preserves_multiline_string_contents() {
        let source = "x = \"\"\"a\n\n\nb   \nc\"\"\"\n";
        assert_eq!(clean_source(source, "python").unwrap(), source);
    }

    #[test]
    fn inserts_pass_for_docstring_only_bodies() {
        let source = "def f():\n    \"\"\"doc\"\"\"\n\nclass C:\n    \"\"\"doc\"\"\"\n\nasync def g():\n    \"\"\"doc\"\"\"\n";
        let cleaned = clean_source(source, "python").unwrap();
        let expected = "def f():\n    pass\n\nclass C:\n    pass\n\nasync def g():\n    pass\n";
        assert_eq!(cleaned, expected);
    }

    #[test]
    fn inserts_pass_for_parenthesized_docstring_only_body() {
        let source = "def f():\n    (\n        \"\"\"doc\"\"\"\n    )\n";
        assert_eq!(
            clean_source(source, "python").unwrap(),
            "def f():\n    pass\n"
        );
    }

    #[test]
    fn preserves_inline_docstring_suite() {
        let source = "def f(): \"\"\"doc\"\"\"; return 1\n";
        assert_eq!(
            clean_source(source, "python").unwrap(),
            "def f(): return 1\n"
        );
    }

    #[test]
    fn preserves_shebang_and_encoding_cookie() {
        let source = "#!/usr/bin/env python3\n# -*- coding: utf-8 -*-\n# gone\nprint(1)\n";
        assert_eq!(
            clean_source(source, "python").unwrap(),
            "#!/usr/bin/env python3\n# -*- coding: utf-8 -*-\n\nprint(1)\n"
        );
    }

    #[test]
    fn raises_on_invalid_syntax() {
        assert!(clean_source("def (:\n", "python").is_err());
    }

    #[test]
    fn deletes_docstring_lines_instead_of_blanking_them() {
        let source = "def f():\n    \"\"\"first line\n\n    last line\"\"\"\n    return 1\n";
        assert_eq!(
            clean_source(source, "python").unwrap(),
            "def f():\n    return 1\n"
        );
    }

    #[test]
    fn keeps_blank_lines_surrounding_a_removed_docstring() {
        let after = "def f():\n    \"\"\"doc\"\"\"\n\n    return 1\n";
        assert_eq!(
            clean_source(after, "python").unwrap(),
            "def f():\n\n    return 1\n"
        );
        let before = "class C:\n\n    \"\"\"doc\"\"\"\n    value = 1\n";
        assert_eq!(
            clean_source(before, "python").unwrap(),
            "class C:\n\n    value = 1\n"
        );
    }

    #[test]
    fn module_docstrings_leave_no_blank_line() {
        assert_eq!(
            clean_source("\"\"\"module\"\"\"\n\nimport os\n", "python").unwrap(),
            "import os\n"
        );
        assert_eq!(
            clean_source("\"\"\"module\"\"\"\nimport os\n", "python").unwrap(),
            "import os\n"
        );
    }

    #[test]
    fn deletes_trailing_comment_on_docstring_line() {
        let source = "def f():\n    \"\"\"doc\"\"\"  # explains the docstring\n    return 1\n";
        assert_eq!(
            clean_source(source, "python").unwrap(),
            "def f():\n    return 1\n"
        );
    }

    #[test]
    fn collapses_comment_blank_lines() {
        let source = "# a\n# b\n\n\n# c\nx = 1  # tail\n";
        assert_eq!(clean_source(source, "python").unwrap(), "x = 1\n");
    }

    #[test]
    fn c_removes_both_comment_forms_and_preserves_string_markers() {
        let source =
            "char *url = \"https://example.test/a/*b*/\"; // line\nint x; /* block\ncomment */\n";
        let cleaned = clean_source(source, "c").unwrap();
        assert!(cleaned.contains("\"https://example.test/a/*b*/\""));
        assert!(!cleaned.contains("line"));
        assert!(!cleaned.contains("block"));
        assert_eq!(cleaned.matches('\n').count(), source.matches('\n').count());
    }

    #[test]
    fn css_removes_block_comments_and_preserves_string_markers() {
        let source = "a { content: \"/* keep */\"; /* remove */ color: red; }\n";
        let cleaned = clean_source(source, "css").unwrap();
        assert!(cleaned.contains("\"/* keep */\""));
        assert!(!cleaned.contains("remove"));
        assert!(cleaned.contains("color: red"));
    }

    #[test]
    fn css_preserves_double_slash_lines() {
        let source = "// not a css comment\na { color: red; /* remove */ }\n";
        let cleaned = clean_source(source, "css").unwrap();
        assert!(cleaned.starts_with("// not a css comment\n"));
        assert!(!cleaned.contains("remove"));
    }

    #[test]
    fn rust_removes_line_and_nested_block_comments() {
        let source = "fn main() { // line comment\n    let value = 1; /* outer /* nested */ outer tail */\n}\n";
        let cleaned = clean_source(source, "rust").unwrap();
        assert!(!cleaned.contains("line comment"));
        assert!(!cleaned.contains("nested"));
        assert!(!cleaned.contains("outer tail"));
        assert_eq!(cleaned.matches('\n').count(), source.matches('\n').count());
    }

    #[test]
    fn rust_preserves_raw_strings_characters_and_lifetimes() {
        let source = "fn borrow<'a>(value: &'a str) -> &'a str {\n    let text = r###\"// keep /* keep */ \"## keep\"###; // remove\n    let byte_text = br#\"/* byte raw */ // preserved\"#;\n    let slash = '/';\n    let escaped = \"quote: \\\" // still a string\";\n    value /* strip */\n}\n";
        let cleaned = clean_source(source, "rust").unwrap();
        assert!(cleaned.contains("r###\"// keep /* keep */ \"## keep\"###"));
        assert!(cleaned.contains("br#\"/* byte raw */ // preserved\"#"));
        assert!(cleaned.contains("let slash = '/';"));
        assert!(cleaned.contains("'a"));
        assert!(cleaned.contains("// still a string"));
        assert!(!cleaned.contains("remove"));
        assert!(!cleaned.contains("strip"));
    }

    #[test]
    fn rust_cleaned_output_compiles() {
        if std::process::Command::new("rustc")
            .arg("--version")
            .output()
            .is_err()
        {
            return;
        }
        let source = "pub fn get<'a>(value: &'a str) -> &'a str {\n    let raw = r##\"/* preserved */ // preserved\"##; // remove\n    let byte = br#\"// preserved\"#;\n    let ch = '/';\n    let _ = (raw, byte, ch);\n    value /* outer /* nested */ comment */\n}\n";
        let cleaned = clean_source(source, "rust").unwrap();
        let directory = std::env::temp_dir().join(format!("rmcm-rustc-{}", process::id()));
        fs::create_dir_all(&directory).unwrap();
        let source_path = directory.join("cleaned.rs");
        fs::write(&source_path, &cleaned).unwrap();
        let output = std::process::Command::new("rustc")
            .args([
                "--edition=2021",
                "--crate-type=lib",
                "--emit=metadata",
                "-o",
            ])
            .arg(directory.join("cleaned.rmeta"))
            .arg(&source_path)
            .output()
            .unwrap();
        let _ = fs::remove_dir_all(&directory);
        assert!(
            output.status.success(),
            "{}",
            String::from_utf8_lossy(&output.stderr)
        );
    }
}
