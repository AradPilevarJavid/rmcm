use std::fs;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::process;
use std::time::{SystemTime, UNIX_EPOCH};

use rmcm::{SourceLanguage, clean_source};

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

struct Options {
    input: Option<String>,
    all: Option<String>,
    language: SourceLanguage,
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
        language: SourceLanguage::default(),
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
                let name = value(&mut index)?;
                options.language = SourceLanguage::from_name(&name)
                    .ok_or_else(|| format!("unsupported language: {name}"))?;
            }
            "--python" => options.language = SourceLanguage::Python,
            "-c" => options.language = SourceLanguage::C,
            "--css" => options.language = SourceLanguage::Css,
            "-r" | "--rust" => options.language = SourceLanguage::Rust,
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
    let target = PathBuf::from(path);
    let directory = target.parent().unwrap_or_else(|| Path::new("."));
    let name = target
        .file_name()
        .and_then(|name| name.to_str())
        .unwrap_or("output");
    let stamp = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |duration| duration.as_nanos());
    let temporary = directory.join(format!(".{name}.rmcm-{}-{stamp}.tmp", process::id()));
    fs::write(&temporary, text).map_err(|error| error.to_string())?;
    fs::rename(&temporary, &target).map_err(|error| {
        let _ = fs::remove_file(&temporary);
        error.to_string()
    })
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
        let mut paths: Vec<PathBuf> = entries
            .filter_map(|entry| entry.ok())
            .map(|entry| entry.path())
            .collect();
        paths.sort();
        for path in paths {
            if path.is_dir() {
                let name = path
                    .file_name()
                    .and_then(|name| name.to_str())
                    .unwrap_or("");
                if name.starts_with('.') || matches!(name, "__pycache__" | "node_modules") {
                    continue;
                }
                walk(&path, cleaned, failures);
            } else if let Some(language) = SourceLanguage::for_path(&path) {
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
    let cleaned = match clean_source(&source, options.language) {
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
