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

#[test]
fn invalid_click_modifiers_fail_before_window_lookup() {
    Command::cargo_bin("e2e")
        .unwrap()
        .args([
            "--title",
            "__e2e_不存在的窗口__",
            "--click",
            "10,10",
            "--click-modifiers",
            "HYPER",
        ])
        .assert()
        .failure()
        .stderr(predicates::str::contains("未知点击修饰键"));
}