
use super::*;
use std::{fs, process};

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
        clean_source(source, SourceLanguage::Python).unwrap(),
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
    assert_eq!(
        clean_source(source, SourceLanguage::Python).unwrap(),
        source
    );
}

#[test]
fn removes_multiline_and_parenthesized_docstrings() {
    let source = "def function():\n    (\n        \"\"\"first line\n        second line\"\"\"\n    )\n    return 1\n";
    assert_eq!(
        clean_source(source, SourceLanguage::Python).unwrap(),
        "def function():\n    return 1\n"
    );
}

#[test]
fn preserves_multiline_string_contents() {
    let source = "x = \"\"\"a\n\n\nb   \nc\"\"\"\n";
    assert_eq!(
        clean_source(source, SourceLanguage::Python).unwrap(),
        source
    );
}

#[test]
fn inserts_pass_for_docstring_only_bodies() {
    let source = "def f():\n    \"\"\"doc\"\"\"\n\nclass C:\n    \"\"\"doc\"\"\"\n\nasync def g():\n    \"\"\"doc\"\"\"\n";
    let cleaned = clean_source(source, SourceLanguage::Python).unwrap();
    let expected = "def f():\n    pass\n\nclass C:\n    pass\n\nasync def g():\n    pass\n";
    assert_eq!(cleaned, expected);
}

#[test]
fn inserts_pass_for_parenthesized_docstring_only_body() {
    let source = "def f():\n    (\n        \"\"\"doc\"\"\"\n    )\n";
    assert_eq!(
        clean_source(source, SourceLanguage::Python).unwrap(),
        "def f():\n    pass\n"
    );
}

#[test]
fn preserves_inline_docstring_suite() {
    let source = "def f(): \"\"\"doc\"\"\"; return 1\n";
    assert_eq!(
        clean_source(source, SourceLanguage::Python).unwrap(),
        "def f(): return 1\n"
    );
}

#[test]
fn preserves_shebang_and_encoding_cookie() {
    let source = "#!/usr/bin/env python3\n# -*- coding: utf-8 -*-\n# gone\nprint(1)\n";
    assert_eq!(
        clean_source(source, SourceLanguage::Python).unwrap(),
        "#!/usr/bin/env python3\n# -*- coding: utf-8 -*-\n\nprint(1)\n"
    );
}

#[test]
fn raises_on_invalid_syntax() {
    assert!(clean_source("def (:\n", SourceLanguage::Python).is_err());
}

#[test]
fn deletes_docstring_lines_instead_of_blanking_them() {
    let source = "def f():\n    \"\"\"first line\n\n    last line\"\"\"\n    return 1\n";
    assert_eq!(
        clean_source(source, SourceLanguage::Python).unwrap(),
        "def f():\n    return 1\n"
    );
}

#[test]
fn keeps_blank_lines_surrounding_a_removed_docstring() {
    let after = "def f():\n    \"\"\"doc\"\"\"\n\n    return 1\n";
    assert_eq!(
        clean_source(after, SourceLanguage::Python).unwrap(),
        "def f():\n\n    return 1\n"
    );
    let before = "class C:\n\n    \"\"\"doc\"\"\"\n    value = 1\n";
    assert_eq!(
        clean_source(before, SourceLanguage::Python).unwrap(),
        "class C:\n\n    value = 1\n"
    );
}

#[test]
fn module_docstrings_leave_no_blank_line() {
    assert_eq!(
        clean_source("\"\"\"module\"\"\"\n\nimport os\n", SourceLanguage::Python).unwrap(),
        "import os\n"
    );
    assert_eq!(
        clean_source("\"\"\"module\"\"\"\nimport os\n", SourceLanguage::Python).unwrap(),
        "import os\n"
    );
}

#[test]
fn deletes_trailing_comment_on_docstring_line() {
    let source = "def f():\n    \"\"\"doc\"\"\"  # explains the docstring\n    return 1\n";
    assert_eq!(
        clean_source(source, SourceLanguage::Python).unwrap(),
        "def f():\n    return 1\n"
    );
}

#[test]
fn collapses_comment_blank_lines() {
    let source = "# a\n# b\n\n\n# c\nx = 1  # tail\n";
    assert_eq!(
        clean_source(source, SourceLanguage::Python).unwrap(),
        "x = 1\n"
    );
}

#[test]
fn c_removes_both_comment_forms_and_preserves_string_markers() {
    let source =
        "char *url = \"https://example.test/a/*b*/\"; // line\nint x; /* block\ncomment */\n";
    let cleaned = clean_source(source, SourceLanguage::C).unwrap();
    assert!(cleaned.contains("\"https://example.test/a/*b*/\""));
    assert!(!cleaned.contains("line"));
    assert!(!cleaned.contains("block"));
    assert_eq!(cleaned.matches('\n').count(), source.matches('\n').count());
}

#[test]
fn css_removes_block_comments_and_preserves_string_markers() {
    let source = "a { content: \"/* keep */\"; /* remove */ color: red; }\n";
    let cleaned = clean_source(source, SourceLanguage::Css).unwrap();
    assert!(cleaned.contains("\"/* keep */\""));
    assert!(!cleaned.contains("remove"));
    assert!(cleaned.contains("color: red"));
}

#[test]
fn css_does_not_treat_double_slash_as_a_comment() {
    let source = "a { color: red; }\n// not a css comment\n";
    let cleaned = clean_source(source, SourceLanguage::Css).unwrap();
    assert_eq!(cleaned, source);
}

#[test]
fn rust_removes_line_and_nested_block_comments() {
    let source =
        "fn main() { // line comment\n    let value = 1; /* outer /* nested */ outer tail */\n}\n";
    let cleaned = clean_source(source, SourceLanguage::Rust).unwrap();
    assert!(!cleaned.contains("line comment"));
    assert!(!cleaned.contains("nested"));
    assert!(!cleaned.contains("outer tail"));
    assert_eq!(cleaned.matches('\n').count(), source.matches('\n').count());
}

#[test]
fn rust_preserves_raw_strings_characters_and_lifetimes() {
    let source = "fn borrow<'a>(value: &'a str) -> &'a str {\n    let text = r###\"// keep /* keep */ \"## keep\"###; // remove\n    let byte_text = br#\"/* byte raw */ // preserved\"#;\n    let slash = '/';\n    let escaped = \"quote: \\\" // still a string\";\n    value /* strip */\n}\n";
    let cleaned = clean_source(source, SourceLanguage::Rust).unwrap();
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
    let cleaned = clean_source(source, SourceLanguage::Rust).unwrap();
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
