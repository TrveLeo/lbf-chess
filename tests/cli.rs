use std::process::Command;

#[test]
fn binary_prints_engine_id() {
    let output = Command::new(env!("CARGO_BIN_EXE_lbf-chess"))
        .output()
        .expect("engine binary should start");

    assert!(output.status.success());
    let stdout = String::from_utf8(output.stdout).expect("output should be UTF-8");
    assert_eq!(stdout.trim_end(), lbf_chess::ENGINE_ID);
}

#[test]
fn perft_command_prints_the_total() {
    let output = Command::new(env!("CARGO_BIN_EXE_lbf-chess"))
        .args(["perft", "3"])
        .output()
        .expect("engine binary should start");

    assert!(output.status.success());
    let stdout = String::from_utf8(output.stdout).expect("output should be UTF-8");
    assert!(stdout.contains("total: 8902 "), "{stdout}");
}
