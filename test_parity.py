"""Parity corpus: keep rmcm.py and the Rust port behaviour identical.

Each case pins the exact output of ``clean_source``. Set ``RMCM_RUST_BIN`` to
the Rust executable to run the same corpus against both implementations.
"""

import os
import subprocess
import unittest
from pathlib import Path

from rmcm import clean_source

# Each case is (language, name, source, expected clean_source output).
CASES = [
    (
        'python',
        'module docstring and comments',
        ('#!/usr/bin/env python3\n'
         '# -*- coding: utf-8 -*-\n'
         '"""Module docstring."""\n'
         '# a comment\n'
         '\n'
         'import os  # trailing comment\n'
         '\n'
         '\n'
         'def f(a, b=1):\n'
         '    """Docstring.\n'
         '\n'
         '    More text.\n'
         '    """\n'
         '    # leading comment\n'
         '    return a + b  # inline\n'
         '\n'
         '\n'
         'class C:\n'
         '    """Class docstring."""\n'
         '    x = 1\n'
         '\n'
         '\n'
         'class D:\n'
         '    """Only docstring."""\n'
         '\n'
         '\n'
         'async def g():\n'
         '    """Async docstring."""\n'
         '    pass\n'),
        ('#!/usr/bin/env python3\n'
         '# -*- coding: utf-8 -*-\n'
         '\n'
         'import os\n'
         '\n'
         'def f(a, b=1):\n'
         '\n'
         '    return a + b\n'
         '\n'
         'class C:\n'
         '    x = 1\n'
         '\n'
         'class D:\n'
         '    pass\n'
         '\n'
         'async def g():\n'
         '    pass\n'),
    ),
    (
        'python',
        'only-docstring body gets pass',
        'def f():\n    """Just a docstring."""\n',
        'def f():\n    pass\n',
    ),
    (
        'python',
        'multiline parenthesized docstring',
        ('def f():\n'
         '    (\n'
         '        "line one"\n'
         '        "line two"\n'
         '    )\n'
         '    return 1\n'),
        'def f():\n    return 1\n',
    ),
    (
        'python',
        'nested functions',
        ('def outer():\n'
         '    """Outer."""\n'
         '    def inner():\n'
         '        """Inner."""\n'
         '        def deepest():\n'
         '            """Deepest."""\n'
         '        return deepest\n'
         '    return inner\n'),
        ('def outer():\n'
         '    def inner():\n'
         '        def deepest():\n'
         '            pass\n'
         '        return deepest\n'
         '    return inner\n'),
    ),
    (
        'python',
        'inline docstring with semicolon',
        'def f(): """doc"""; return 1\n',
        'def f(): return 1\n',
    ),
    (
        'python',
        'inline docstring alone',
        'def f(): """doc"""\n',
        'def f(): pass\n',
    ),
    (
        'python',
        'shebang and coding cookie',
        '#!/usr/bin/env python\n# -*- coding: latin-1 -*-\n# real comment\nx = 1\n',
        '#!/usr/bin/env python\n# -*- coding: latin-1 -*-\n\nx = 1\n',
    ),
    (
        'python',
        'f and byte strings are not docstrings',
        ('def f():\n'
         '    f"""not docstring {1}"""\n'
         '    b"""not docstring"""\n'
         '    r"""raw string"""\n'
         '    return 1\n'),
        ('def f():\n'
         '    f"""not docstring {1}"""\n'
         '    b"""not docstring"""\n'
         '    r"""raw string"""\n'
         '    return 1\n'),
    ),
    (
        'python',
        'strings containing comment markers',
        ('s = "# not a comment"\n'
         't = "// not a comment"\n'
         'u = """multi\n'
         '# line\n'
         '"""\n'
         '# real comment\n'),
        's = "# not a comment"\nt = "// not a comment"\nu = """multi\n# line\n"""\n',
    ),
    (
        'python',
        'docstring trailing comment',
        'def f():\n    """doc"""  # explains it\n    return 1\n',
        'def f():\n    return 1\n',
    ),
    (
        'python',
        'blank line collapsing',
        ('import os\n'
         '\n'
         '\n'
         '\n'
         'def f():\n'
         '\n'
         '\n'
         '    """doc"""\n'
         '    return 1\n'
         '\n'
         '\n'
         '\n'
         '\n'
         'x = 2\n'),
        'import os\n\ndef f():\n\n    return 1\n\nx = 2\n',
    ),
    (
        'python',
        'CRLF',
        ('import os\r\n'
         '\r\n'
         '# comment\r\n'
         'def f():\r\n'
         '    """doc"""\r\n'
         '    return 1\r\n'),
        'import os\n\ndef f():\n    return 1\n',
    ),
    (
        'python',
        'tabs',
        'def f():\n\t"""doc"""\n\t# comment\n\treturn 1\n',
        'def f():\n\n\treturn 1\n',
    ),
    (
        'python',
        'unicode columns',
        ('d = {"é": 1}  # comment with ünïcode\n'
         'def f():\n'
         '    """döc"""\n'
         '    return "héllo"  # tail\n'),
        'd = {"é": 1}\ndef f():\n    return "héllo"\n',
    ),
    (
        'python',
        'decorators',
        '@decorator\n# comment between\ndef f():\n    """doc"""\n    return 1\n',
        '@decorator\n\ndef f():\n    return 1\n',
    ),
    (
        'python',
        'triple single quotes',
        "def f():\n    '''doc'''\n    return 1\n",
        'def f():\n    return 1\n',
    ),
    (
        'python',
        'escaped quotes in docstring',
        'def f():\n    """has \\"\\"\\" inside"""\n    return 1\n',
        'def f():\n    return 1\n',
    ),
    (
        'python',
        'comment only file',
        '# one\n# two\n\n# three\n',
        '\n',
    ),
    (
        'python',
        'no trailing newline',
        'def f():\n    """doc"""\n    return 1',
        'def f():\n    return 1\n',
    ),
    (
        'python',
        'class docstring only then pass',
        'class A:\n    """Doc."""\n',
        'class A:\n    pass\n',
    ),
    (
        'python',
        'docstring after code in same line suite',
        'if True: pass\ndef f():\n    """doc"""; x = 1\n',
        'if True: pass\ndef f():\n    x = 1\n',
    ),
    (
        'python',
        'empty file',
        '',
        '\n',
    ),
    (
        'python',
        'whitespace only',
        '   \n\n\t\n',
        '\n',
    ),
    (
        'c',
        'line and block comments',
        ('#include <stdio.h>\n'
         '// line comment\n'
         'int main(void) {\n'
         '    /* block\n'
         '       comment */\n'
         '    char *s = "// not a comment";\n'
         "    char c = '/';\n"
         '    printf("%s/*nope*/", s);  // tail\n'
         '    return 0;\n'
         '}\n'),
        ('#include <stdio.h>\n'
         '               \n'
         'int main(void) {\n'
         '            \n'
         '                 \n'
         '    char *s = "// not a comment";\n'
         "    char c = '/';\n"
         '    printf("%s/*nope*/", s);         \n'
         '    return 0;\n'
         '}\n'),
    ),
    (
        'c',
        'CRLF and tabs',
        'int x;\r\n// c\r\n/*\r\n\tblock\r\n*/\r\nint y;\r\n',
        'int x;\r\n    \r\n  \r\n\t     \r\n  \r\nint y;\r\n',
    ),
    (
        'c',
        'unterminated block comment',
        'int x;\n/* never ends\n',
        'int x;\n/* never ends\n',
    ),
    (
        'c',
        'escaped quote in string',
        'char *s = "a\\"//b"; // tail\n',
        'char *s = "a\\"//b";        \n',
    ),
    (
        'css',
        'css block comments',
        ('/* header */\n'
         'body {\n'
         '    color: red; /* inline */\n'
         '    content: "/* not a comment */";\n'
         '}\n'
         '// not a css comment\n'),
        ('            \n'
         'body {\n'
         '    color: red;             \n'
         '    content: "/* not a comment */";\n'
         '}\n'
         '// not a css comment\n'),
    ),
    (
        'css',
        'unterminated css comment',
        'a { } /* oops\n',
        'a { } /* oops\n',
    ),
    (
        'rust',
        'rust comments and literals',
        ('//! inner doc\n'
         '/// outer doc\n'
         'fn main() {\n'
         '    // line comment\n'
         '    /* block /* nested */ still comment */\n'
         '    let s = "// not a comment /* nor this */";\n'
         '    let r = r#"raw " // string"#;\n'
         '    let b = br##"raw bytes /* x */"##;\n'
         '    let c = c"c string // no";\n'
         '    let ch = \'"\';\n'
         '    let life: &\'static str = "x"; // tail\n'
         '}\n'),
        ('             \n'
         '             \n'
         'fn main() {\n'
         '                   \n'
         '                                          \n'
         '    let s = "// not a comment /* nor this */";\n'
         '    let r = r#"raw " // string"#;\n'
         '    let b = br##"raw bytes /* x */"##;\n'
         '    let c = c"c string // no";\n'
         '    let ch = \'"\';\n'
         '    let life: &\'static str = "x";        \n'
         '}\n'),
    ),
    (
        'rust',
        'rust char escapes',
        ('fn f() {\n'
         "    let a = '\\'';\n"
         "    let b = '\\u{1F600}';\n"
         "    let c = 'x'; // c\n"
         '}\n'),
        ('fn f() {\n'
         "    let a = '\\'';\n"
         "    let b = '\\u{1F600}';\n"
         "    let c = 'x';     \n"
         '}\n'),
    ),
    (
        'rust',
        'rust raw string with hashes',
        'let x = r###"a */ b"###; // t\n',
        'let x = r###"a */ b"###;     \n',
    ),
    (
        'rust',
        'rust nested block comment',
        '/* a /* b /* c */ d */ e */\nfn main() {}\n',
        '                           \nfn main() {}\n',
    ),
    (
        'rust',
        'rust unterminated block',
        'fn main() { /* oops\n',
        'fn main() { /* oops\n',
    ),
    (
        'rust',
        'rust doc comment only',
        '/// doc\n//! inner\n',
        '       \n         \n',
    ),
]


def find_rust_binary():
    """Return an explicitly selected Rust binary, if one was provided."""
    override = os.environ.get("RMCM_RUST_BIN")
    return Path(override) if override else None


class ParityCorpusTests(unittest.TestCase):
    maxDiff = None

    def test_clean_source_matches_golden_output(self):
        for language, name, source, expected in CASES:
            with self.subTest(language=language, case=name):
                self.assertEqual(clean_source(source, language), expected)

    def test_rust_port_matches_rmcm(self):
        binary = find_rust_binary()
        if binary is None:
            self.skipTest(
                "set RMCM_RUST_BIN to the Rust executable to run parity checks"
            )
        if not binary.is_file():
            self.fail(f"RMCM_RUST_BIN does not point to a file: {binary}")
        for language, name, source, expected in CASES:
            with self.subTest(language=language, case=name):
                completed = subprocess.run(
                    [str(binary), "-l", language, "-i", "-", "-p"],
                    input=source.encode("utf-8"),
                    capture_output=True,
                )
                self.assertEqual(
                    completed.returncode,
                    0,
                    completed.stderr.decode("utf-8", "replace"),
                )
                # Compare raw bytes so CRLF output is not newline-translated.
                self.assertEqual(completed.stdout.decode("utf-8"), expected)

    def test_c_spliced_line_comment_matches_rust(self):
        binary = find_rust_binary()
        if binary is None:
            self.skipTest("set RMCM_RUST_BIN to the Rust executable to run parity checks")
        if not binary.is_file():
            self.fail(f"RMCM_RUST_BIN does not point to a file: {binary}")

        source = (
            "int before; // comment continues "
            + "\\"
            + "\n"
            + "int hidden;\n"
            + "int after;\n"
        )
        expected = clean_source(source, "c")
        completed = subprocess.run(
            [str(binary), "-c", "-i", "-", "-p"],
            input=source.encode("utf-8"),
            capture_output=True,
        )
        self.assertEqual(completed.returncode, 0, completed.stderr.decode("utf-8", "replace"))
        self.assertEqual(completed.stdout.decode("utf-8"), expected)


if __name__ == "__main__":
    unittest.main()
