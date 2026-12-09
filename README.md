# rmcm

`rmcm` removes comments from Python, C, CSS, and Rust source files. It uses
Tree-sitter to identify comments without touching comment-like text inside
strings. For C,
CSS, and Rust, comment removal preserves newlines and leaves whitespace between
surrounding code tokens. For Python, docstrings are removed as well.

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
usage: rmcm [-h] (INPUT | -i INPUT | -a [DIRECTORY]) [-l {python,c,css,rust}]
            [--python] [-c] [--css] [-r] [-o OUTPUT | -O] [-p]

Remove comments from source files (Python is the default).

options:
  -h, --help            show this help message and exit
  INPUT                 positional input file, same as -i INPUT ('-' for stdin)
  -i, --input INPUT     path to input file ('-' for stdin)
  -a, --all [DIRECTORY]
                        recursively remove comments from every supported file
                        under DIRECTORY (default: current directory)
  -l, --language, --lang {python,c,css,rust}
                        source language
  --python              select Python
  -c                    select C-style comments
  --css                 select CSS comments
  -r, --rust            select Rust comments
  -o, --output OUTPUT   path to output file
  -O, --overwrite       overwrite input file (default behavior)
  -p, --print           print output to stdout (default stdin behavior)
```


## Commands

Select a target with either the first positional argument, `-i PATH` / `--input PATH` or `-a [DIRECTORY]` /
`--all [DIRECTORY]`.

### Single files

When reading from files, language is inferred from the file extension. Explicitly set the source language with one of:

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
`//` can be left in place. In all modes, `-i -` or giving no input reads source from standard input.

### Whole directories

`-a` / `--all` walks the directory (the current directory when no path is given)
recursively and cleans every supported file in place. The language is chosen by
file extension: `.py` and `.pyw` as Python, `.c` and `.h` as C, `.css` as CSS,
and `.rs` as Rust. Other files are left untouched, as are hidden directories
and `__pycache__`/`node_modules`. Symlinks are skipped. Failed files are
reported and left as they were; the command exits nonzero if any file failed.

### Output

Choose where the result goes:

- `-o PATH` / `--output PATH` writes to a separate file atomically.
- `-O` / `--overwrite` replaces the input file. This cannot be used with
  standard input. (default for files)
- `-p` / `--print` prints the result to standard output. It can be combined
  with either file destination; by itself it is enough to select an output. (default for standard output)

`-o` and `-O` are mutually exclusive. These options apply to `-i` only and are
rejected with `-a`, which always writes in place. File output prints a status
message to standard output. Errors go to standard error and return a nonzero
exit status.

Examples:

```bash
# Quick usage
rmcm code.py
rmcm code.c
rmcm code.rs
rmcm code.css

# Write cleaned source to a separate file
rmcm -i input.py -o output.py

# Select the language explicitly
rmcm --rust input.txt

# Read Python source from a pipe and print the result
cat input.py | rmcm -l python

# Clean every supported file under the current directory
rmcm -a

# Clean a project subtree
rmcm -a src
```

## Development

Run the Rust unit and command-line tests with `cargo test --locked`.
