use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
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

fn rmcm() -> Command {
    Command::new(env!("CARGO_BIN_EXE_rmcm"))
}

fn run_stdin(args: &[&str], input: &str) -> std::process::Output {
    let mut child = rmcm()
        .args(args)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    child
        .stdin
        .take()
        .unwrap()
        .write_all(input.as_bytes())
        .unwrap();
    child.wait_with_output().unwrap()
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

    let output = run_stdin(
        &["--rust", "-i", "-", "-p"],
        "fn main() { let s = r#\"/* keep */\"#; // remove\n}\n",
    );
    let cleaned = String::from_utf8_lossy(&output.stdout);
    assert!(cleaned.contains("r#\"/* keep */\"#"));
    assert!(!cleaned.contains("remove"));

    let output = run_stdin(
        &["--css", "-i", "-", "-p"],
        "a { /* remove */ color: red; }\n",
    );
    assert!(output.status.success());
    assert!(!String::from_utf8_lossy(&output.stdout).contains("remove"));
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

#[cfg(unix)]
#[test]
fn overwrite_preserves_permissions_and_follows_symlinks() {
    use std::os::unix::fs::{PermissionsExt, symlink};

    let directory = TempDir::new();
    let target = directory.file("target.py", "# remove\nx = 1\n");
    let link = directory.path().join("input.py");
    fs::set_permissions(&target, fs::Permissions::from_mode(0o751)).unwrap();
    symlink(&target, &link).unwrap();

    let output = rmcm()
        .args(["-i", link.to_str().unwrap(), "-O"])
        .output()
        .unwrap();
    assert!(output.status.success());
    assert!(
        fs::symlink_metadata(&link)
            .unwrap()
            .file_type()
            .is_symlink()
    );
    assert_eq!(fs::read_to_string(&target).unwrap(), "x = 1\n");
    assert_eq!(
        fs::metadata(&target).unwrap().permissions().mode() & 0o777,
        0o751
    );
}

#[cfg(unix)]
#[test]
fn all_skips_symbolic_links() {
    use std::os::unix::fs::symlink;

    let directory = TempDir::new();
    let tree = directory.path().join("tree");
    let outside = directory.path().join("outside");
    fs::create_dir_all(&tree).unwrap();
    fs::create_dir_all(&outside).unwrap();
    let outside_file = directory.file("outside/file.py", "# keep\nx = 1\n");
    let file_link = tree.join("linked.py");
    let directory_link = tree.join("linked-directory");
    symlink(&outside_file, &file_link).unwrap();
    symlink(&outside, &directory_link).unwrap();

    let output = rmcm()
        .args(["-a", tree.to_str().unwrap()])
        .output()
        .unwrap();
    assert!(output.status.success());
    assert!(
        fs::symlink_metadata(&file_link)
            .unwrap()
            .file_type()
            .is_symlink()
    );
    assert!(
        fs::symlink_metadata(&directory_link)
            .unwrap()
            .file_type()
            .is_symlink()
    );
    assert_eq!(fs::read_to_string(outside_file).unwrap(), "# keep\nx = 1\n");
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
