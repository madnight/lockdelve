// SPDX-License-Identifier: GPL-2.0-or-later
use std::process::{Command, Output};
fn cli(args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_physlock-rs"))
        .args(args)
        .output()
        .unwrap()
}
#[test]
fn help_and_version_do_not_need_a_console() {
    let help = cli(&["--help"]);
    assert!(help.status.success());
    assert!(String::from_utf8_lossy(&help.stdout).contains("[-dhLlmsv] [-p MSG]"));
    let version = cli(&["-v"]);
    assert!(version.status.success());
    assert_eq!(
        String::from_utf8_lossy(&version.stdout),
        "physlock-rs 0.1.0\n"
    );
}
#[test]
fn invalid_command_has_nonzero_status_and_explains_why() {
    let result = cli(&["-p"]);
    assert_eq!(result.status.code(), Some(1));
    assert!(String::from_utf8_lossy(&result.stderr).contains("-p requires a message"));
}
#[test]
fn nonroot_requests_fail_before_trying_to_lock() {
    if unsafe { libc::getuid() } == 0 {
        return;
    }
    for args in [&[][..], &["-d"], &["-l"], &["-L"]] {
        let result = cli(args);
        assert_eq!(result.status.code(), Some(1));
        assert!(String::from_utf8_lossy(&result.stderr).contains("run as root"));
    }
}
