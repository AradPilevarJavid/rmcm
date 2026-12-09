use std::fs;
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};
use std::process;
use std::time::{SystemTime, UNIX_EPOCH};

use rmcm::{SourceLanguage, clean_source};

const HELP: &str = "\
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
fn unsupported_extension(input: &str) -> String {
    match Path::new(input).extension().and_then(|ext| ext.to_str()) {
        Some(ext) => format!(
            "unsupported file extension: .{ext} for {input} (use -l/--language to choose one)"
        ),
        None => format!(
            "cannot infer language for {input}: no file extension (use -l/--language to choose one)"
        ),
    }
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
    let mut language_explicit = false;
    while index < args.len() {
        let raw_arg = args[index].as_str();
        let (arg, attached) = match raw_arg.split_once('=') {
            Some((name @ ("--input" | "--output" | "--language" | "--lang" | "--all"), value)) => {
                (name, Some(value))
            }
            _ => (raw_arg, None),
        };
        let value = |index: &mut usize| -> Result<String, String> {
            if let Some(value) = attached {
                return Ok(value.to_string());
            }
            *index += 1;
            args.get(*index)
                .filter(|value| value.as_str() == "-" || !value.starts_with('-'))
                .cloned()
                .ok_or_else(|| format!("option {arg} requires a value"))
        };
        match arg {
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
                if let Some(directory) = attached {
                    options.all = Some(directory.to_string());
                } else if next.is_some_and(|next| !next.starts_with('-')) {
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
                language_explicit = true;
            }
            "--python" => {options.language = SourceLanguage::Python; language_explicit = true;}
            "-c" => {options.language = SourceLanguage::C; language_explicit = true;}
            "--css" => {options.language = SourceLanguage::Css; language_explicit = true;}
            "-r" | "--rust" => {options.language = SourceLanguage::Rust; language_explicit = true;}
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
            _ if arg == "-" || (!arg.starts_with('-') && !arg.starts_with("--")) => {
                if target_seen {
                    return Err(
                        "cannot combine multiple inputs (positional, -i/--input, -a/--all)"
                            .to_string(),
                    );
                }
                target_seen = true;
                options.input = Some(arg.to_string());
            }
            "--" => {
                index += 1;
                while index < args.len() {
                    if target_seen {
                        return Err("cannot combine multiple input files".to_string());
                    }
                    target_seen = true;
                    options.input = Some(args[index].clone());
                    index += 1;
                }
                break;
            }
            _ => return Err(format!("unrecognized option: {arg}")),
        }
        index += 1;
    }

    if options.input.is_none() && options.all.is_none() {
        options.input = Some("-".to_string());
    }
    if options.all.is_some() && (options.print || options.overwrite || options.output.is_some()) {
        return Err("-a/--all cannot be combined with -p, -o or -O".to_string());
    }
    if !options.print && !options.overwrite && options.output.is_none() && options.all.is_none() {
        if options.input.as_deref() == Some("-"){
            options.print = true;
        }
        else {
        options.overwrite = true;            
        }
    }
    if options.all.is_none() {
        if let Some(input) = options.input.as_deref() && input != "-" {
            match fs::metadata(input) {
                Ok(metadata) if metadata.is_dir() => return Err(format!("{input} is a directory (use -a/--all to clean a directory)")),
                Ok(metadata) if !metadata.is_file() => return Err(format!("{input} is a not a file")),
                Ok(_) => {}
                Err(error) => return Err(format!("cannot access input {input}: {error}")),
            }
        }
        if !language_explicit && let Some(input) = options.input.as_deref() {
            match SourceLanguage::for_path(Path::new(input)) {
                Some(language) => options.language = language,
                None => return Err(unsupported_extension(input)),
            }
        }
    }
    Ok(options)
}

fn read_input(input: &str) -> io::Result<String> {
    if input != "-" {
        return fs::read_to_string(input);
    }
    let mut source = String::new();
    io::stdin().read_to_string(&mut source)?;
    Ok(source)
}

fn write_atomic(target: &Path, text: &str) -> io::Result<()> {
    let directory = target.parent().unwrap_or_else(|| Path::new("."));
    let stamp = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |duration| duration.as_nanos());
    let temporary = directory.join(format!(".rmcm-{}-{stamp}.tmp", process::id()));
    let mut file = fs::File::create_new(&temporary)?;
    let written = file.write_all(text.as_bytes());
    drop(file);
    let result = written.and_then(|()| fs::rename(&temporary, target));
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
        let mut children = Vec::new();
        for entry in entries {
            match entry {
                Ok(entry) => children.push(entry),
                Err(error) => failures.push((directory.to_path_buf(), error.to_string())),
            }
        }
        children.sort_by_key(|entry| entry.file_name());
        for entry in children {
            let path = entry.path();
            let kind = match entry.file_type() {
                Ok(kind) => kind,
                Err(error) => {
                    failures.push((path, error.to_string()));
                    continue;
                }
            };
            // Skip symlinks and special files so a recursive run stays under
            // the requested directory and never reads from a pipe or device.
            if kind.is_dir() {
                let name = path
                    .file_name()
                    .and_then(|name| name.to_str())
                    .unwrap_or("");
                if name.starts_with('.') || matches!(name, "__pycache__" | "node_modules") {
                    continue;
                }
                walk(&path, cleaned, failures);
            } else if kind.is_file()
                && let Some(language) = SourceLanguage::for_path(&path)
            {
                let result = (|| {
                    let source = fs::read_to_string(&path).map_err(|error| error.to_string())?;
                    let cleaned_source = clean_source(&source, language)?;
                    write_atomic(&path, &cleaned_source).map_err(|error| error.to_string())
                })();
                match result {
                    Ok(()) => {
                        *cleaned += 1;
                        println!("Cleaned {}", path.display());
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

    let input = options.input.as_deref().unwrap();
    if options.overwrite && input == "-" {
        return usage_error("cannot overwrite stdin");
    }

    let output_path = if options.overwrite {
        Some(input.to_string())
    } else {
        options.output.clone()
    };

    let source = match read_input(input) {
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
        if let Err(error) = write_atomic(Path::new(path), &cleaned) {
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
