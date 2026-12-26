use std::{
    fs,
    io::Read,
    process::{Command, Stdio},
};

#[test]
fn closed_stdout_is_success_without_panic() {
    let path = std::path::Path::new(env!("CARGO_TARGET_TMPDIR")).join("broken-pipe.awl");
    let mut source = String::new();
    for n in 1..=3000 {
        source.push_str(&format!(
            "FUNCTION FC {n} : VOID\nBEGIN\nNETWORK\nTITLE =\n      NOP   0;\nEND_FUNCTION\n\n"
        ));
    }
    fs::write(&path, source).unwrap();
    let binary = env!("CARGO_BIN_EXE_sclbench");
    let args = ["inspect", "--json", path.to_str().unwrap()];
    let complete = Command::new(binary).args(args).output().unwrap();
    assert!(complete.status.success());
    assert!(
        complete.stdout.len() > 256 * 1024,
        "output was {} bytes",
        complete.stdout.len()
    );

    let mut child = Command::new(binary)
        .args(args)
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let mut first_bytes = [0; 16];
    child
        .stdout
        .as_mut()
        .unwrap()
        .read_exact(&mut first_bytes)
        .unwrap();
    drop(child.stdout.take());
    let result = child.wait_with_output().unwrap();
    assert!(result.status.success(), "status: {}", result.status);
    assert!(!String::from_utf8_lossy(&result.stderr).contains("panicked"));
}

#[test]
fn help_says_what_the_tool_does_and_the_order_of_commands() {
    let out = Command::new(env!("CARGO_BIN_EXE_sclbench"))
        .arg("--help")
        .output()
        .unwrap();
    assert!(out.status.success());
    let text = String::from_utf8(out.stdout).unwrap();
    let first = text.lines().next().unwrap();
    assert!(first.contains("SCL"), "first line: {first}");
    let order = text.find("Typical order").expect("order block");
    let import = text[order..].find("import").unwrap();
    let build = text[order..].find("build").unwrap();
    assert!(import < build);
    assert!(text.contains("Exit codes:"));
}
