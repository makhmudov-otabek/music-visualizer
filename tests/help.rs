//! Runs the program the way a shell does.

use std::{
    io::pipe,
    process::{Command, Stdio},
};

/// As in `music-visualizer --help | head -1`, when `head` is already done.
#[test]
fn help_that_nobody_reads_is_no_problem() {
    let (reader, writer) = pipe().unwrap();
    drop(reader);
    let result = Command::new(env!("CARGO_BIN_EXE_music-visualizer"))
        .arg("--help")
        .stdout(writer)
        .stderr(Stdio::piped())
        .output()
        .unwrap();
    assert_eq!(String::from_utf8_lossy(&result.stderr), "");
    assert!(result.status.success());
}
