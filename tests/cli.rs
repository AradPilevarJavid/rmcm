mod common;

use common::{rmcm, run_stdin};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

static COUNTER: AtomicU64 = AtomicU64::new(0);

struct TempDir(PathBuf);

impl TempDir {
    fn new() -> Self {
        let path = std::env::temp_dir().join(format!(
            "rmcm-test-{}-{}",
            std::process::id(),
            COUNTER.fetch_add(1, Ordering::Relaxed)
        ));
        fs::create_dir_all(&path).unwrap();
        Self(path)
    }

    fn path(&self) -> &Path {
        &self.0
    }

    fn file(&self, relative: &str, contents: &str) -> PathBuf {
        let path = self.0.join(relative);
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent).unwrap();
        }
        fs::write(&path, contents).unwrap();
        path
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

#[test]
fn print_has_no_extra_blank_line() {
    let directory = TempDir::new();
    let path = directory.file("input.py", "# c\nx = 1\n");
    let output = rmcm()
        .args(["-i", path.to_str().unwrap(), "-p"])
        .output()
        .unwrap();
    assert!(output.status.success());
    assert_eq!(String::from_utf8_lossy(&output.stdout), "x = 1\n");
}

#[test]
fn reads_from_stdin() {
    let output = run_stdin(&["-i", "-", "-p"], "# c\nx = 1\n");
    assert!(output.status.success());
    assert_eq!(String::from_utf8_lossy(&output.stdout), "x = 1\n");
}

#[test]
fn accepts_long_options_with_attached_values() {
    let directory = TempDir::new();
    let target = directory.path().join("cleaned.c");
    let output = run_stdin(
        &[
            "--input=-",
            "--lang=c",
            &format!("--output={}", target.display()),
        ],
        "int x; // remove\n",
    );
    assert!(output.status.success(), "{:?}", output);
    assert_eq!(fs::read_to_string(target).unwrap(), "int x;          \n");

    let input = directory.file("demo.py", "# remove\nx = 1\n");
    let output = rmcm()
        .arg(format!("--all={}", directory.path().display()))
        .output()
        .unwrap();
    assert!(output.status.success(), "{:?}", output);
    assert_eq!(fs::read_to_string(input).unwrap(), "x = 1\n");
}

#[cfg(unix)]
#[test]
fn all_does_not_follow_symlinks() {
    let directory = TempDir::new();
    let outside = TempDir::new();
    let source = "# keep\nx = 1\n";
    let outside_file = outside.file("outside.py", source);
    let linked_file = directory.path().join("linked.py");
    std::os::unix::fs::symlink(&outside_file, &linked_file).unwrap();
    std::os::unix::fs::symlink(outside.path(), directory.path().join("nested")).unwrap();
    std::os::unix::fs::symlink(directory.path(), directory.path().join("loop")).unwrap();
    let output = rmcm().arg("-a").arg(directory.path()).output().unwrap();
    assert!(output.status.success(), "{:?}", output);
    assert!(linked_file.is_symlink());
    assert_eq!(fs::read_to_string(outside_file).unwrap(), source);
}

#[test]
fn help_lists_all_options() {
    let output = rmcm().arg("--help").output().unwrap();
    assert!(output.status.success());
    let help = String::from_utf8_lossy(&output.stdout);
    for expected in [
        "--input INPUT",
        "--output OUTPUT",
        "--overwrite",
        "--print",
        "--all",
        "--python",
        "-c",
        "--css",
        "--rust",
    ] {
        assert!(help.contains(expected), "missing {expected} in help");
    }
}

#[test]
fn all_recursively_cleans_supported_files_in_place() {
    let directory = TempDir::new();
    directory.file("top.py", "# remove\nx = 1\n");
    let c_file = directory.file("pkg/nested/lib.c", "int v; // remove\n");
    let css_file = directory.file("pkg/nested/style.css", "a { /* remove */ color: red; }\n");
    let rust_file = directory.file("pkg/nested/main.rs", "fn main() {} // remove\n");
    let untouched = directory.file("notes.txt", "# keep\n");
    let hidden = directory.file(".hidden/skip.py", "# keep\nx = 1\n");

    let output = rmcm()
        .args(["-a", directory.path().to_str().unwrap()])
        .output()
        .unwrap();
    assert!(output.status.success());

    assert_eq!(
        fs::read_to_string(directory.path().join("top.py")).unwrap(),
        "x = 1\n"
    );
    assert!(!fs::read_to_string(&c_file).unwrap().contains("remove"));
    assert!(!fs::read_to_string(&css_file).unwrap().contains("remove"));
    assert!(!fs::read_to_string(&rust_file).unwrap().contains("remove"));
    assert_eq!(fs::read_to_string(&untouched).unwrap(), "# keep\n");
    assert_eq!(fs::read_to_string(&hidden).unwrap(), "# keep\nx = 1\n");
}

#[test]
fn all_defaults_to_current_directory() {
    let directory = TempDir::new();
    let path = directory.file("input.py", "# remove\nx = 1\n");
    let output = rmcm()
        .current_dir(directory.path())
        .arg("-a")
        .output()
        .unwrap();
    assert!(output.status.success());
    assert_eq!(fs::read_to_string(&path).unwrap(), "x = 1\n");
}

#[test]
fn all_reports_failures_and_keeps_files() {
    let directory = TempDir::new();
    let good = directory.file("good.py", "# remove\nx = 1\n");
    let bad = directory.file("bad.py", "def (: # broken\n");
    let output = rmcm()
        .args(["-a", directory.path().to_str().unwrap()])
        .output()
        .unwrap();
    assert_eq!(output.status.code(), Some(1));
    let errors = String::from_utf8_lossy(&output.stderr);
    assert!(errors.contains("bad.py"));
    assert_eq!(fs::read_to_string(&bad).unwrap(), "def (: # broken\n");
    assert_eq!(fs::read_to_string(&good).unwrap(), "x = 1\n");
}

#[test]
fn all_rejects_print_and_output_options() {
    let directory = TempDir::new();
    let path = directory.path().to_str().unwrap().to_string();
    for extra in [vec!["-p"], vec!["-O"], vec!["-o", "out"]] {
        let mut args = vec!["-a", &path];
        args.extend(extra);
        let output = rmcm().args(&args).output().unwrap();
        assert_eq!(output.status.code(), Some(2));
    }
}

#[test]
fn language_selectors_write_cleaned_source() {
    let directory = TempDir::new();
    let source = directory.file("input.c", "int value = 1; // remove\n");
    let output_path = directory.path().join("output.c");
    let output = rmcm()
        .args([
            "-c",
            "-i",
            source.to_str().unwrap(),
            "-o",
            output_path.to_str().unwrap(),
        ])
        .output()
        .unwrap();
    assert!(output.status.success());
    assert_eq!(
        fs::read_to_string(&output_path).unwrap(),
        "int value = 1;          \n"
    );

    let source = directory.file(
        "input.rs",
        "fn main() { let s = r#\"/* keep */\"#; // remove\n}\n",
    );
    let output_path = directory.path().join("output.rs");
    let output = rmcm()
        .arg("--rust")
        .arg("-i")
        .arg(&source)
        .arg("-o")
        .arg(&output_path)
        .output()
        .unwrap();
    assert!(output.status.success());
    assert_eq!(
        fs::read_to_string(output_path).unwrap(),
        "fn main() { let s = r#\"/* keep */\"#;          \n}\n",
    );

    let output = run_stdin(
        &["--css", "-i", "-", "-p"],
        "a { /* remove */ color: red; }\n",
    );
    assert!(output.status.success());
    assert!(!String::from_utf8_lossy(&output.stdout).contains("remove"));
}

#[test]
fn python_selector_and_implicit_default() {
    for selector in [&[][..], &["--python"], &["--lang", "python"]] {
        let directory = TempDir::new();
        let source = directory.file("input.py", "# remove\nx = 1\n");
        let output_path = directory.path().join("output.py");
        let output = rmcm()
            .args(selector)
            .arg("-i")
            .arg(source)
            .arg("-o")
            .arg(&output_path)
            .output()
            .unwrap();
        assert!(output.status.success(), "selector {selector:?}");
        assert_eq!(fs::read_to_string(output_path).unwrap(), "x = 1\n");
    }
}

#[test]
fn overwrite_replaces_the_input_file() {
    let directory = TempDir::new();
    let path = directory.file("input.py", "# remove\nx = 1\n");
    let output = rmcm()
        .args(["-i", path.to_str().unwrap(), "-O"])
        .output()
        .unwrap();
    assert!(output.status.success());
    assert_eq!(fs::read_to_string(&path).unwrap(), "x = 1\n");
}

#[test]
fn requires_an_output_selection() {
    let directory = TempDir::new();
    let path = directory.file("input.py", "x = 1\n");
    let output = rmcm()
        .args(["-i", path.to_str().unwrap()])
        .output()
        .unwrap();
    assert_eq!(output.status.code(), Some(2));
}

#[test]
fn reports_invalid_python_without_writing() {
    let directory = TempDir::new();
    let path = directory.file("input.py", "def (:\n");
    let output_path = directory.path().join("output.py");
    let output = rmcm()
        .args([
            "-i",
            path.to_str().unwrap(),
            "-o",
            output_path.to_str().unwrap(),
        ])
        .output()
        .unwrap();
    assert_eq!(output.status.code(), Some(1));
    assert!(String::from_utf8_lossy(&output.stderr).contains("invalid syntax"));
    assert!(!output_path.exists());
}
