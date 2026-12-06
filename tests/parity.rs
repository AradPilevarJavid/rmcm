mod common;

use common::run_stdin;

// These fixtures pin the original CLI's behavior, including whitespace and line endings.
macro_rules! golden {
    ($name:ident, $language:literal, $unchanged:expr,) => {
        golden!($name, $language, $unchanged, $unchanged,);
    };
    ($name:ident, $language:literal, $source:expr, $expected:expr,) => {
        #[test]
        fn $name() {
            let output = run_stdin(&["-l", $language, "-i", "-", "-p"], $source);
            assert!(
                output.status.success(),
                "{}",
                String::from_utf8_lossy(&output.stderr),
            );
            // Decode without newline translation so the assertion can show source text.
            assert_eq!(String::from_utf8(output.stdout).unwrap(), $expected);
        }
    };
}

golden!(
    python_module_docstring_and_comments,
    "python",
    concat!(
        "#!/usr/bin/env python3\n",
        "# -*- coding: utf-8 -*-\n",
        "\"\"\"Module docstring.\"\"\"\n",
        "# a comment\n",
        "\n",
        "import os  # trailing comment\n",
        "\n",
        "\n",
        "def f(a, b=1):\n",
        "    \"\"\"Docstring.\n",
        "\n",
        "    More text.\n",
        "    \"\"\"\n",
        "    # leading comment\n",
        "    return a + b  # inline\n",
        "\n",
        "\n",
        "class C:\n",
        "    \"\"\"Class docstring.\"\"\"\n",
        "    x = 1\n",
        "\n",
        "\n",
        "class D:\n",
        "    \"\"\"Only docstring.\"\"\"\n",
        "\n",
        "\n",
        "async def g():\n",
        "    \"\"\"Async docstring.\"\"\"\n",
        "    pass\n",
    ),
    concat!(
        "#!/usr/bin/env python3\n",
        "# -*- coding: utf-8 -*-\n",
        "\n",
        "import os\n",
        "\n",
        "def f(a, b=1):\n",
        "\n",
        "    return a + b\n",
        "\n",
        "class C:\n",
        "    x = 1\n",
        "\n",
        "class D:\n",
        "    pass\n",
        "\n",
        "async def g():\n",
        "    pass\n",
    ),
);

golden!(
    python_only_docstring_body_gets_pass,
    "python",
    "def f():\n    \"\"\"Just a docstring.\"\"\"\n",
    "def f():\n    pass\n",
);

golden!(
    python_multiline_parenthesized_docstring,
    "python",
    "def f():\n    (\n        \"line one\"\n        \"line two\"\n    )\n    return 1\n",
    "def f():\n    return 1\n",
);

golden!(
    python_nested_functions,
    "python",
    concat!(
        "def outer():\n",
        "    \"\"\"Outer.\"\"\"\n",
        "    def inner():\n",
        "        \"\"\"Inner.\"\"\"\n",
        "        def deepest():\n",
        "            \"\"\"Deepest.\"\"\"\n",
        "        return deepest\n",
        "    return inner\n",
    ),
    concat!(
        "def outer():\n",
        "    def inner():\n",
        "        def deepest():\n",
        "            pass\n",
        "        return deepest\n",
        "    return inner\n",
    ),
);

golden!(
    python_inline_docstring_with_semicolon,
    "python",
    "def f(): \"\"\"doc\"\"\"; return 1\n",
    "def f(): return 1\n",
);

golden!(
    python_inline_docstring_alone,
    "python",
    "def f(): \"\"\"doc\"\"\"\n",
    "def f(): pass\n",
);

golden!(
    python_shebang_and_coding_cookie,
    "python",
    "#!/usr/bin/env python\n# -*- coding: latin-1 -*-\n# real comment\nx = 1\n",
    "#!/usr/bin/env python\n# -*- coding: latin-1 -*-\n\nx = 1\n",
);

golden!(
    python_f_and_byte_strings_are_not_docstrings,
    "python",
    concat!(
        "def f():\n",
        "    f\"\"\"not docstring {1}\"\"\"\n",
        "    b\"\"\"not docstring\"\"\"\n",
        "    r\"\"\"raw string\"\"\"\n",
        "    return 1\n",
    ),
);

golden!(
    python_tuples_are_not_docstrings,
    "python",
    concat!(
        "\"one item\",\n",
        "def f():\n",
        "    \"first item\", None\n",
        "    return 1\n",
    ),
);

#[test]
fn python_rejects_empty_suites() {
    for source in [
        "def f():\n",
        "def f():\n    # missing body\n",
        "class C:\n    # missing body\n",
        "if True:\n    # missing body\n",
    ] {
        let output = run_stdin(&["-l", "python", "-i", "-", "-p"], source);
        assert_eq!(output.status.code(), Some(1), "{source:?}");
        assert!(output.stdout.is_empty(), "{source:?}");
        assert!(
            String::from_utf8_lossy(&output.stderr).contains("invalid syntax"),
            "{source:?}",
        );
    }
}

golden!(
    python_strings_containing_comment_markers,
    "python",
    concat!(
        "s = \"# not a comment\"\n",
        "t = \"// not a comment\"\n",
        "u = \"\"\"multi\n",
        "# line\n",
        "\"\"\"\n",
        "# real comment\n",
    ),
    "s = \"# not a comment\"\nt = \"// not a comment\"\nu = \"\"\"multi\n# line\n\"\"\"\n",
);

golden!(
    python_docstring_trailing_comment,
    "python",
    "def f():\n    \"\"\"doc\"\"\"  # explains it\n    return 1\n",
    "def f():\n    return 1\n",
);

golden!(
    python_blank_line_collapsing,
    "python",
    "import os\n\n\n\ndef f():\n\n\n    \"\"\"doc\"\"\"\n    return 1\n\n\n\n\nx = 2\n",
    "import os\n\ndef f():\n\n    return 1\n\nx = 2\n",
);

golden!(
    python_crlf,
    "python",
    "import os\r\n\r\n# comment\r\ndef f():\r\n    \"\"\"doc\"\"\"\r\n    return 1\r\n",
    "import os\n\ndef f():\n    return 1\n",
);

golden!(
    python_tabs,
    "python",
    "def f():\n\t\"\"\"doc\"\"\"\n\t# comment\n\treturn 1\n",
    "def f():\n\n\treturn 1\n",
);

golden!(
    python_unicode_columns,
    "python",
    concat!(
        "d = {\"é\": 1}  # comment with ünïcode\n",
        "def f():\n",
        "    \"\"\"döc\"\"\"\n",
        "    return \"héllo\"  # tail\n",
    ),
    "d = {\"é\": 1}\ndef f():\n    return \"héllo\"\n",
);

golden!(
    python_decorators,
    "python",
    "@decorator\n# comment between\ndef f():\n    \"\"\"doc\"\"\"\n    return 1\n",
    "@decorator\n\ndef f():\n    return 1\n",
);

golden!(
    python_triple_single_quotes,
    "python",
    "def f():\n    '''doc'''\n    return 1\n",
    "def f():\n    return 1\n",
);

golden!(
    python_escaped_quotes_in_docstring,
    "python",
    "def f():\n    \"\"\"has \\\"\\\"\\\" inside\"\"\"\n    return 1\n",
    "def f():\n    return 1\n",
);

golden!(
    python_comment_only_file,
    "python",
    "# one\n# two\n\n# three\n",
    "\n",
);

golden!(
    python_no_trailing_newline,
    "python",
    "def f():\n    \"\"\"doc\"\"\"\n    return 1",
    "def f():\n    return 1\n",
);

golden!(
    python_class_docstring_only_then_pass,
    "python",
    "class A:\n    \"\"\"Doc.\"\"\"\n",
    "class A:\n    pass\n",
);

golden!(
    python_docstring_after_code_in_same_line_suite,
    "python",
    "if True: pass\ndef f():\n    \"\"\"doc\"\"\"; x = 1\n",
    "if True: pass\ndef f():\n    x = 1\n",
);

golden!(python_empty_file, "python", "", "\n",);

golden!(python_whitespace_only, "python", "   \n\n\t\n", "\n",);

golden!(
    c_line_and_block_comments,
    "c",
    concat!(
        "#include <stdio.h>\n",
        "// line comment\n",
        "int main(void) {\n",
        "    /* block\n",
        "       comment */\n",
        "    char *s = \"// not a comment\";\n",
        "    char c = '/';\n",
        "    printf(\"%s/*nope*/\", s);  // tail\n",
        "    return 0;\n",
        "}\n",
    ),
    concat!(
        "#include <stdio.h>\n",
        "               \n",
        "int main(void) {\n",
        "            \n",
        "                 \n",
        "    char *s = \"// not a comment\";\n",
        "    char c = '/';\n",
        "    printf(\"%s/*nope*/\", s);         \n",
        "    return 0;\n",
        "}\n",
    ),
);

golden!(
    c_crlf_and_tabs,
    "c",
    "int x;\r\n// c\r\n/*\r\n\tblock\r\n*/\r\nint y;\r\n",
    "int x;\r\n    \r\n  \r\n\t     \r\n  \r\nint y;\r\n",
);

golden!(
    c_unicode_comment_width,
    "c",
    "int x; /* café 水 😀 */\n",
    "int x;               \n",
);

golden!(c_unterminated_block_comment, "c", "int x;\n/* never ends\n",);

golden!(
    c_escaped_quote_in_string,
    "c",
    "char *s = \"a\\\"//b\"; // tail\n",
    "char *s = \"a\\\"//b\";        \n",
);

golden!(
    css_block_comments,
    "css",
    concat!(
        "/* header */\n",
        "body {\n",
        "    color: red; /* inline */\n",
        "    content: \"/* not a comment */\";\n",
        "}\n",
        "// not a css comment\n",
    ),
    concat!(
        "            \n",
        "body {\n",
        "    color: red;             \n",
        "    content: \"/* not a comment */\";\n",
        "}\n",
        "// not a css comment\n",
    ),
);

golden!(css_unterminated_block_comment, "css", "a { } /* oops\n",);

golden!(
    css_unicode_comment_width,
    "css",
    "a { /* café 水 😀 */ }\n",
    "a {                }\n",
);

golden!(
    rust_comments_and_literals,
    "rust",
    concat!(
        "//! inner doc\n",
        "/// outer doc\n",
        "fn main() {\n",
        "    // line comment\n",
        "    /* block /* nested */ still comment */\n",
        "    let s = \"// not a comment /* nor this */\";\n",
        "    let r = r#\"raw \" // string\"#;\n",
        "    let b = br##\"raw bytes /* x */\"##;\n",
        "    let c = c\"c string // no\";\n",
        "    let ch = '\"';\n",
        "    let life: &'static str = \"x\"; // tail\n",
        "}\n",
    ),
    concat!(
        "             \n",
        "             \n",
        "fn main() {\n",
        "                   \n",
        "                                          \n",
        "    let s = \"// not a comment /* nor this */\";\n",
        "    let r = r#\"raw \" // string\"#;\n",
        "    let b = br##\"raw bytes /* x */\"##;\n",
        "    let c = c\"c string // no\";\n",
        "    let ch = '\"';\n",
        "    let life: &'static str = \"x\";        \n",
        "}\n",
    ),
);

golden!(
    rust_char_escapes,
    "rust",
    "fn f() {\n    let a = '\\'';\n    let b = '\\u{1F600}';\n    let c = 'x'; // c\n}\n",
    "fn f() {\n    let a = '\\'';\n    let b = '\\u{1F600}';\n    let c = 'x';     \n}\n",
);

golden!(
    rust_raw_string_with_hashes,
    "rust",
    "let x = r###\"a */ b\"###; // t\n",
    "let x = r###\"a */ b\"###;     \n",
);

golden!(
    rust_nested_block_comment,
    "rust",
    "/* a /* b /* c */ d */ e */\nfn main() {}\n",
    "                           \nfn main() {}\n",
);

golden!(
    rust_unterminated_block_comment,
    "rust",
    "fn main() { /* oops\n",
);

golden!(
    rust_doc_comment_only,
    "rust",
    "/// doc\n//! inner\n",
    "       \n         \n",
);

golden!(
    rust_unicode_comment_width,
    "rust",
    "/// café\npub fn f() {/* café 水 😀 */}\n",
    "        \npub fn f() {              }\n",
);
