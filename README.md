# rmcm

`rmcm` removes comments from Python, C, CSS, and Rust source files. It uses
Tree-sitter to identify comments without touching comment-like text inside
strings. Python is the default and its docstrings are removed as well. For C,
CSS, and Rust, comment removal preserves newlines and leaves whitespace between
surrounding code tokens.

Input must be UTF-8. Convert files in other encodings before running rmcm.

## Requirements and installation

Building from source requires Cargo, Rust 1.90 or later, and a C compiler for
the Tree-sitter grammars. The installed command does not require Python.

Install into Cargo's bin directory from a cloned source tree:

```sh
git clone https://github.com/thecosmomancer/rmcm.git
cd rmcm
cargo install --locked --path .
```

For a system install, run `bash setup.sh` to install to `/usr/local/bin/rmcm`.
The script builds as the current user and uses `sudo` for the final install
only if necessary. To install under another prefix, run
`RMCM_PREFIX="$HOME/.local" bash setup.sh`.

To try the command without installing it, run `cargo run --locked -- --help`.

Nix users can add `inputs.rmcm.packages.${system}.default`
to `environment.systemPackages` or Home Manager's `home.packages`; for a
one-off invocation from a clone, use:

```sh
nix run . -- --help
```

## Help

Run `rmcm --help` for the options supported by the installed command:

```text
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
```

Python is selected by default. Use `--python` or `--lang python` to state it
explicitly. `-p` retains its existing meaning: print the cleaned source to
standard output.

## Commands

Select a target with either `-i PATH` / `--input PATH` or `-a [DIRECTORY]` /
`--all [DIRECTORY]`.

### Single files

Set the source language with one of:

- `--python` or `--lang python` for Python (the default). Removes Python
  comments and module, class, and function docstrings.
- `-c` or `--lang c` for standard C line (`//`) and block (`/* ... */`)
  comments.
- `--css` or `--lang css` for CSS block (`/* ... */`) comments.
- `-r`, `--rust`, or `--lang rust` for Rust `//` comments and nested
  `/* ... */` comments. Rust raw strings, byte strings, character literals,
  and lifetimes are preserved.

The C selector handles standard C lexical strings and character literals; it
does not claim C++-specific syntax. Comments are removed where Tree-sitter
recognizes them: some comments in C macro bodies or on CSS lines containing
`//` can be left in place. In all modes, `-i -` reads source from standard input.

### Whole directories

`-a` / `--all` walks the directory (the current directory when no path is given)
recursively and cleans every supported file in place. The language is chosen by
file extension: `.py` and `.pyw` as Python, `.c` and `.h` as C, `.css` as CSS,
and `.rs` as Rust. Other files are left untouched, as are hidden directories
and `__pycache__`/`node_modules`. Symlinks are skipped. Failed files are
reported and left as they were; the command exits nonzero if any file failed.

```sh
# Clean every supported file under the current directory
rmcm -a

# Clean a project subtree
rmcm -a src
```

### Output

Choose where the result goes:

- `-o PATH` / `--output PATH` writes to a separate file atomically.
- `-O` / `--overwrite` replaces the input file. This cannot be used with
  standard input.
- `-p` / `--print` prints the result to standard output. It can be combined
  with either file destination; by itself it is enough to select an output.

`-o` and `-O` are mutually exclusive. These options apply to `-i` only and are
rejected with `-a`, which always writes in place. File output prints a status
message to standard output. Errors go to standard error and return a nonzero
exit status.

Examples:

```sh
# Python is the default; write cleaned source separately
rmcm -i input.py -o output.py

# Select Python explicitly (the -p option below means print)
rmcm --python -i input.py -p

# Remove C comments as requested
rmcm -c -i input.c -o output.c

# Remove CSS comments in place
rmcm --css -i styles.css -O

# Remove Rust comments while preserving Rust literals
rmcm --rust -i src/main.rs -o /tmp/main.cleaned.rs

# Read Python source from a pipe and print the result
cat input.py | rmcm -i - -p
```

## Development

Run the Rust unit and command-line tests with `cargo test --locked`.

## License

MIT. See [LICENSE](LICENSE).
