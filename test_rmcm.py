import contextlib
import io
import os
import shutil
import stat
import subprocess
import tempfile
import unittest
import unittest.mock

from rmcm import clean_source, main, remove_comments_and_docstrings


class DocstringRemovalTests(unittest.TestCase):
    def test_removes_docstrings_in_all_supported_scopes(self):
        source = '''"""module"""
class Example:
    r"""class"""

    def method(self):
        'method'
        return 1

async def other():
    """async"""
    return 2
'''
        self.assertEqual(
            remove_comments_and_docstrings(source),
            "class Example:\n\n    def method(self):\n        return 1\n\nasync def other():\n    return 2\n",
        )

    def test_preserves_non_docstring_strings(self):
        source = '''value = """assigned"""
"""not a docstring"""
items = [
    """item""",
]
def function():
    f"""not a docstring {1}"""
    if True:
        """not a docstring"""
'''
        self.assertEqual(
            remove_comments_and_docstrings(source),
            source,
        )

    def test_removes_multiline_and_parenthesized_docstrings(self):
        source = '''def function():
    (
        """first line
        second line"""
    )
    return 1
'''
        self.assertEqual(
            remove_comments_and_docstrings(source),
            "def function():\n    return 1\n",
        )

    def test_preserves_multiline_string_contents(self):
        source = 'x = """a\n\n\nb   \nc"""\n'
        self.assertEqual(remove_comments_and_docstrings(source), source)

    def test_inserts_pass_for_docstring_only_bodies(self):
        source = (
            'def f():\n    """doc"""\n\n'
            'class C:\n    """doc"""\n\n'
            'async def g():\n    """doc"""\n'
        )
        cleaned = remove_comments_and_docstrings(source)
        compile(cleaned, "<test>", "exec")
        self.assertNotIn("doc", cleaned)
        self.assertEqual(cleaned.count("pass"), 3)

    def test_inserts_pass_for_parenthesized_docstring_only_body(self):
        source = 'def f():\n    (\n        """doc"""\n    )\n'
        self.assertEqual(
            remove_comments_and_docstrings(source),
            "def f():\n    pass\n",
        )

    def test_preserves_inline_docstring_suite(self):
        source = 'def f(): """doc"""; return 1\n'
        cleaned = remove_comments_and_docstrings(source)
        compile(cleaned, "<test>", "exec")
        self.assertEqual(cleaned, "def f(): return 1\n")

    def test_preserves_shebang_and_encoding_cookie(self):
        source = (
            "#!/usr/bin/env python3\n"
            "# -*- coding: utf-8 -*-\n"
            "# gone\n"
            "print(1)\n"
        )
        self.assertEqual(
            remove_comments_and_docstrings(source),
            "#!/usr/bin/env python3\n# -*- coding: utf-8 -*-\n\nprint(1)\n",
        )

    def test_raises_on_invalid_syntax(self):
        with self.assertRaises(SyntaxError):
            remove_comments_and_docstrings("def (:\n")


class DocstringLineRemovalTests(unittest.TestCase):
    """A removed docstring must delete its line, not blank it out."""

    def test_single_line_docstring_line_is_deleted(self):
        source = 'def f():\n    """doc"""\n    return 1\n'
        self.assertEqual(
            remove_comments_and_docstrings(source),
            "def f():\n    return 1\n",
        )

    def test_multiline_docstring_deletes_every_line_it_covers(self):
        source = (
            "def f():\n"
            '    """first line\n'
            "\n"
            '    last line"""\n'
            "    return 1\n"
        )
        self.assertEqual(
            remove_comments_and_docstrings(source),
            "def f():\n    return 1\n",
        )

    def test_blank_line_after_docstring_is_kept(self):
        source = 'def f():\n    """doc"""\n\n    return 1\n'
        self.assertEqual(
            remove_comments_and_docstrings(source),
            "def f():\n\n    return 1\n",
        )

    def test_blank_line_before_docstring_is_kept(self):
        source = 'class C:\n\n    """doc"""\n    value = 1\n'
        self.assertEqual(
            remove_comments_and_docstrings(source),
            "class C:\n\n    value = 1\n",
        )

    def test_module_docstring_leaves_no_leading_blank_line(self):
        source = '"""module"""\n\nimport os\n'
        self.assertEqual(remove_comments_and_docstrings(source), "import os\n")

    def test_module_docstring_does_not_glue_onto_next_line(self):
        source = '"""module"""\nimport os\n'
        self.assertEqual(remove_comments_and_docstrings(source), "import os\n")

    def test_trailing_comment_on_docstring_line_is_deleted_with_it(self):
        source = 'def f():\n    """doc"""  # explains the docstring\n    return 1\n'
        self.assertEqual(
            remove_comments_and_docstrings(source),
            "def f():\n    return 1\n",
        )

    def test_parenthesized_docstring_deletes_bracket_lines(self):
        source = 'def f():\n    (\n        """doc"""\n    )\n    return 1\n'
        self.assertEqual(
            remove_comments_and_docstrings(source),
            "def f():\n    return 1\n",
        )

    def test_class_body_starts_on_line_after_header(self):
        source = 'class C:\n    """doc"""\n    value = 1\n'
        self.assertEqual(
            remove_comments_and_docstrings(source),
            "class C:\n    value = 1\n",
        )

    def test_docstring_only_body_still_replaces_line_with_pass(self):
        source = 'def f():\n    """doc"""\n\nclass C:\n    """doc"""\n'
        expected = "def f():\n    pass\n\nclass C:\n    pass\n"
        cleaned = remove_comments_and_docstrings(source)
        self.assertEqual(cleaned, expected)
        compile(cleaned, "<test>", "exec")

    def test_inline_docstring_keeps_code_sharing_its_line(self):
        source = 'def f(): """doc"""; return 1\nx = """kept"""\n'
        self.assertEqual(
            remove_comments_and_docstrings(source),
            'def f(): return 1\nx = """kept"""\n',
        )

    def test_inline_docstring_separator_leaves_no_extra_gap(self):
        source = 'def f():\n    """doc"""; x = 1\n'
        self.assertEqual(
            remove_comments_and_docstrings(source),
            "def f():\n    x = 1\n",
        )

    def test_tab_indentation_is_preserved(self):
        source = 'def f():\n\t"""doc"""\n\t# comment\n\treturn 1\n'
        self.assertEqual(
            remove_comments_and_docstrings(source),
            "def f():\n\n\treturn 1\n",
        )

    def test_blank_lines_inside_removed_docstring_do_not_leak(self):
        source = 'def f():\n    """one\n\n    two"""\n    return 1\n'
        cleaned = remove_comments_and_docstrings(source)
        self.assertEqual(cleaned, "def f():\n    return 1\n")
        self.assertNotIn("\n\n", cleaned)


class OtherLanguageTests(unittest.TestCase):
    def test_c_removes_both_comment_forms_and_preserves_string_markers(self):
        source = 'char *url = "https://example.test/a/*b*/"; // line\nint x; /* block\ncomment */\n'
        cleaned = clean_source(source, "c")
        self.assertIn('"https://example.test/a/*b*/"', cleaned)
        self.assertNotIn("line", cleaned)
        self.assertNotIn("block", cleaned)
        self.assertEqual(cleaned.count("\n"), source.count("\n"))

    def test_c_line_comment_continues_across_backslash_newline(self):
        for newline in ("\n", "\r\n"):
            with self.subTest(newline=repr(newline)):
                source = (
                    "int before; // comment continues "
                    + "\\"
                    + newline
                    + "int hidden;"
                    + newline
                    + "int after;"
                    + newline
                )
                cleaned = clean_source(source, "c")
                self.assertIn("int before;", cleaned)
                self.assertNotIn("int hidden;", cleaned)
                self.assertIn("int after;", cleaned)
                self.assertEqual(cleaned.count("\n"), source.count("\n"))

    def test_css_removes_block_comments_and_preserves_string_markers(self):
        source = 'a { content: "/* keep */"; /* remove */ color: red; }\n'
        cleaned = clean_source(source, "css")
        self.assertIn('"/* keep */"', cleaned)
        self.assertNotIn("remove", cleaned)
        self.assertIn("color: red", cleaned)

    def test_unterminated_block_comments_are_left_intact(self):
        for language, source in (
            ("c", "int x;\n/* never ends\n"),
            ("css", "a { } /* oops\n"),
            ("rust", "fn main() { /* oops\n"),
        ):
            with self.subTest(language=language):
                self.assertEqual(clean_source(source, language), source)

    def test_rust_removes_line_and_nested_block_comments(self):
        source = (
            "fn main() { // line comment\n"
            "    let value = 1; /* outer /* nested */ outer tail */\n"
            "}\n"
        )
        cleaned = clean_source(source, "rust")
        self.assertNotIn("line comment", cleaned)
        self.assertNotIn("nested", cleaned)
        self.assertNotIn("outer tail", cleaned)
        self.assertEqual(cleaned.count("\n"), source.count("\n"))

    def test_rust_preserves_raw_strings_characters_and_lifetimes(self):
        source = (
            'fn borrow<\'a>(value: &\'a str) -> &\'a str {\n'
            '    let text = r###"// keep /* keep */ "## keep"###; // remove\n'
            "    let byte_text = br#\"/* byte raw */ // preserved\"#;\n"
            "    let slash = '/';\n"
            '    let escaped = "quote: \\\" // still a string";\n'
            "    value /* strip */\n"
            "}\n"
        )
        cleaned = clean_source(source, "rust")
        self.assertIn("r###\"// keep /* keep */ \"## keep\"###", cleaned)
        self.assertIn('br#"/* byte raw */ // preserved"#', cleaned)
        self.assertIn("let slash = '/';", cleaned)
        self.assertIn("'a", cleaned)
        self.assertIn('// still a string', cleaned)
        self.assertNotIn("remove", cleaned)
        self.assertNotIn("strip", cleaned)

    def test_rust_cleaned_output_compiles_when_rustc_is_available(self):
        rustc = shutil.which("rustc")
        if rustc is None:
            self.skipTest("rustc is not installed")
        source = (
            "pub fn get<'a>(value: &'a str) -> &'a str {\n"
            '    let raw = r##"/* preserved */ // preserved"##; // remove\n'
            "    let byte = br#\"// preserved\"#;\n"
            "    let ch = '/';\n"
            "    let _ = (raw, byte, ch);\n"
            "    value /* outer /* nested */ comment */\n"
            "}\n"
        )
        cleaned = clean_source(source, "rust")
        with tempfile.TemporaryDirectory() as directory:
            for index, text in enumerate((source, cleaned)):
                source_path = os.path.join(directory, f"source_{index}.rs")
                output_path = os.path.join(directory, f"source_{index}.rmeta")
                with open(source_path, "w", encoding="utf-8") as f:
                    f.write(text)
                result = subprocess.run(
                    [rustc, "--edition=2021", "--crate-type=lib", "--emit=metadata", "-o", output_path, source_path],
                    capture_output=True,
                    text=True,
                )
                self.assertEqual(result.returncode, 0, result.stderr)


class CliTests(unittest.TestCase):
    def test_print_has_no_extra_blank_line(self):
        with tempfile.NamedTemporaryFile(
            "w", suffix=".py", delete=False, encoding="utf-8"
        ) as f:
            f.write("# c\nx = 1\n")
            path = f.name
        try:
            buf = io.StringIO()
            with contextlib.redirect_stdout(buf):
                code = main(["-i", path, "-p"])
        finally:
            os.unlink(path)
        self.assertEqual(code, 0)
        self.assertEqual(buf.getvalue(), "x = 1\n")

    def test_overwrite_preserves_file_permissions(self):
        with tempfile.TemporaryDirectory() as directory:
            path = os.path.join(directory, "input.py")
            with open(path, "w", encoding="utf-8") as f:
                f.write("# remove\nx = 1\n")
            os.chmod(path, 0o751)
            with contextlib.redirect_stdout(io.StringIO()):
                code = main(["-i", path, "-O"])
            self.assertEqual(code, 0)
            self.assertEqual(stat.S_IMODE(os.stat(path).st_mode), 0o751)
            with open(path, encoding="utf-8") as f:
                self.assertEqual(f.read(), "x = 1\n")

    def test_overwrite_follows_symlink_without_replacing_it(self):
        with tempfile.TemporaryDirectory() as directory:
            target = os.path.join(directory, "target.py")
            link = os.path.join(directory, "input.py")
            with open(target, "w", encoding="utf-8") as f:
                f.write("# remove\nx = 1\n")
            try:
                os.symlink(target, link)
            except (NotImplementedError, OSError) as error:
                self.skipTest(f"symlinks are unavailable: {error}")
            with contextlib.redirect_stdout(io.StringIO()):
                code = main(["-i", link, "-O"])
            self.assertEqual(code, 0)
            self.assertTrue(os.path.islink(link))
            with open(target, encoding="utf-8") as f:
                self.assertEqual(f.read(), "x = 1\n")

    def test_directory_clean_skips_symlinked_files(self):
        with tempfile.TemporaryDirectory() as parent:
            directory = os.path.join(parent, "tree")
            os.mkdir(directory)
            target = os.path.join(parent, "outside.py")
            link = os.path.join(directory, "linked.py")
            outside_directory = os.path.join(parent, "outside")
            os.mkdir(outside_directory)
            linked_directory = os.path.join(directory, "linked-directory")
            nested_target = os.path.join(outside_directory, "nested.py")
            with open(target, "w", encoding="utf-8") as f:
                f.write("# keep\nx = 1\n")
            with open(nested_target, "w", encoding="utf-8") as f:
                f.write("# keep\ny = 2\n")
            try:
                os.symlink(target, link)
                os.symlink(outside_directory, linked_directory, target_is_directory=True)
            except (NotImplementedError, OSError) as error:
                self.skipTest(f"symlinks are unavailable: {error}")
            with contextlib.redirect_stdout(io.StringIO()):
                code = main(["-a", directory])
            self.assertEqual(code, 0)
            self.assertTrue(os.path.islink(link))
            self.assertTrue(os.path.islink(linked_directory))
            with open(target, encoding="utf-8") as f:
                self.assertEqual(f.read(), "# keep\nx = 1\n")
            with open(nested_target, encoding="utf-8") as f:
                self.assertEqual(f.read(), "# keep\ny = 2\n")

    def test_missing_input_returns_error_without_traceback(self):
        with tempfile.TemporaryDirectory() as directory:
            path = os.path.join(directory, "missing.py")
            errors = io.StringIO()
            with contextlib.redirect_stderr(errors):
                code = main(["-i", path, "-p"])
            self.assertEqual(code, 1)
            self.assertIn("failed to process", errors.getvalue())
            self.assertNotIn("Traceback", errors.getvalue())

    def test_reads_from_stdin(self):
        buf = io.StringIO()
        with unittest.mock.patch("sys.stdin", io.StringIO("# c\nx = 1\n")):
            with contextlib.redirect_stdout(buf):
                code = main(["-i", "-", "-p"])
        self.assertEqual(code, 0)
        self.assertEqual(buf.getvalue(), "x = 1\n")

    def test_help_lists_all_options(self):
        buf = io.StringIO()
        with contextlib.redirect_stdout(buf), self.assertRaises(SystemExit) as result:
            main(["--help"])
        self.assertEqual(result.exception.code, 0)
        self.assertIn("--input INPUT", buf.getvalue())
        self.assertIn("--output OUTPUT", buf.getvalue())
        self.assertIn("--overwrite", buf.getvalue())
        self.assertIn("--print", buf.getvalue())
        self.assertIn("--all", buf.getvalue())
        self.assertIn("--python", buf.getvalue())
        self.assertIn("-c", buf.getvalue())
        self.assertIn("--css", buf.getvalue())
        self.assertIn("--rust", buf.getvalue())

    def test_all_recursively_cleans_supported_files_in_place(self):
        with tempfile.TemporaryDirectory() as directory:
            nested = os.path.join(directory, "pkg", "nested")
            hidden = os.path.join(directory, ".hidden")
            os.makedirs(nested)
            os.makedirs(hidden)
            files = {
                os.path.join(directory, "top.py"): ("# remove\nx = 1\n", "x = 1"),
                os.path.join(nested, "lib.c"): ("int v; // remove\n", "int v;"),
                os.path.join(nested, "style.css"): (
                    "a { /* remove */ color: red; }\n",
                    "color: red",
                ),
                os.path.join(nested, "main.rs"): ("fn main() {} // remove\n", "fn main() {}"),
            }
            for path, (text, _) in files.items():
                with open(path, "w", encoding="utf-8") as f:
                    f.write(text)
            untouched = os.path.join(directory, "notes.txt")
            with open(untouched, "w", encoding="utf-8") as f:
                f.write("# keep\n")
            hidden_file = os.path.join(hidden, "skip.py")
            with open(hidden_file, "w", encoding="utf-8") as f:
                f.write("# keep\nx = 1\n")
            with contextlib.redirect_stdout(io.StringIO()):
                code = main(["-a", directory])
            self.assertEqual(code, 0)
            for path, (_, expected) in files.items():
                with open(path, encoding="utf-8") as f:
                    cleaned = f.read()
                self.assertIn(expected, cleaned)
                self.assertNotIn("remove", cleaned)
            with open(untouched, encoding="utf-8") as f:
                self.assertEqual(f.read(), "# keep\n")
            with open(hidden_file, encoding="utf-8") as f:
                self.assertEqual(f.read(), "# keep\nx = 1\n")

    def test_all_defaults_to_current_directory(self):
        with tempfile.TemporaryDirectory() as directory:
            path = os.path.join(directory, "input.py")
            with open(path, "w", encoding="utf-8") as f:
                f.write("# remove\nx = 1\n")
            previous = os.getcwd()
            os.chdir(directory)
            try:
                with contextlib.redirect_stdout(io.StringIO()):
                    code = main(["-a"])
            finally:
                os.chdir(previous)
            self.assertEqual(code, 0)
            with open(path, encoding="utf-8") as f:
                self.assertEqual(f.read(), "x = 1\n")

    def test_all_reports_failures_and_keeps_files(self):
        with tempfile.TemporaryDirectory() as directory:
            good = os.path.join(directory, "good.py")
            bad = os.path.join(directory, "bad.py")
            with open(good, "w", encoding="utf-8") as f:
                f.write("# remove\nx = 1\n")
            with open(bad, "w", encoding="utf-8") as f:
                f.write("def (: # broken\n")
            errors = io.StringIO()
            with contextlib.redirect_stdout(io.StringIO()), contextlib.redirect_stderr(
                errors
            ):
                code = main(["-a", directory])
            self.assertEqual(code, 1)
            self.assertIn("bad.py", errors.getvalue())
            with open(bad, encoding="utf-8") as f:
                self.assertEqual(f.read(), "def (: # broken\n")
            with open(good, encoding="utf-8") as f:
                self.assertEqual(f.read(), "x = 1\n")

    def test_all_rejects_print_and_output_options(self):
        with tempfile.TemporaryDirectory() as directory:
            for extra in (["-p"], ["-O"], ["-o", os.path.join(directory, "out")]):
                with contextlib.redirect_stderr(io.StringIO()), self.assertRaises(
                    SystemExit
                ) as result:
                    main(["-a", directory] + extra)
                self.assertEqual(result.exception.code, 2)

    def test_c_cli_selector_writes_cleaned_source(self):
        with tempfile.TemporaryDirectory() as directory:
            source_path = os.path.join(directory, "input.c")
            output_path = os.path.join(directory, "output.c")
            with open(source_path, "w", encoding="utf-8") as f:
                f.write("int value = 1; // remove\n")
            with contextlib.redirect_stdout(io.StringIO()):
                code = main(["-c", "-i", source_path, "-o", output_path])
            self.assertEqual(code, 0)
            with open(output_path, encoding="utf-8") as f:
                self.assertEqual(f.read(), "int value = 1;          \n")

    def test_rust_cli_selector_writes_cleaned_source(self):
        with tempfile.TemporaryDirectory() as directory:
            source_path = os.path.join(directory, "input.rs")
            output_path = os.path.join(directory, "output.rs")
            with open(source_path, "w", encoding="utf-8") as f:
                f.write('fn main() { let s = r#"/* keep */"#; // remove\n}\n')
            with contextlib.redirect_stdout(io.StringIO()):
                code = main(["--rust", "-i", source_path, "-o", output_path])
            self.assertEqual(code, 0)
            with open(output_path, encoding="utf-8") as f:
                cleaned = f.read()
            self.assertIn('r#"/* keep */"#', cleaned)
            self.assertNotIn("remove", cleaned)

    def test_python_selector_and_implicit_default(self):
        for selector in ([], ["--python"], ["--lang", "python"]):
            with tempfile.TemporaryDirectory() as directory:
                source_path = os.path.join(directory, "input.py")
                output_path = os.path.join(directory, "output.py")
                with open(source_path, "w", encoding="utf-8") as f:
                    f.write("# remove\nx = 1\n")
                with contextlib.redirect_stdout(io.StringIO()):
                    code = main(selector + ["-i", source_path, "-o", output_path])
                self.assertEqual(code, 0)
                with open(output_path, encoding="utf-8") as f:
                    self.assertEqual(f.read(), "x = 1\n")


if __name__ == "__main__":
    unittest.main()
