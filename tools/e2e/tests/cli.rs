use assert_cmd::Command;

#[test]
fn missing_window_fails() {
    Command::cargo_bin("e2e")
        .unwrap()
        .args(["--title", "__e2e_不存在的窗口__"])
        .assert()
        .failure();
}

#[test]
fn invalid_click_fails() {
    Command::cargo_bin("e2e")
        .unwrap()
        .args(["--title", "x", "--click", "abc"])
        .assert()
        .failure();
}