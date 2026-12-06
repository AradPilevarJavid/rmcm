use std::io::Write;
use std::process::{Command, Output, Stdio};

pub fn rmcm() -> Command {
    Command::new(env!("CARGO_BIN_EXE_rmcm"))
}

pub fn run_stdin(args: &[&str], input: &str) -> Output {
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
