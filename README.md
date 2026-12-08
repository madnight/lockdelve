# lockdelve

lockdelve is a Linux virtual console locker written in Rust. The Cargo package
builds an executable named `physlock-rs`. It switches to a separate virtual
terminal and uses the `physlock` Linux-PAM service to authenticate before
restoring the original terminal.

## Requirements

- Linux virtual consoles and Linux-PAM (`libpam.so.0` and `libpam_misc.so.0`).
- Root privileges. Setuid installation is not supported.
- A reviewed `/etc/pam.d/physlock` policy for normal locking. The program
  refuses to start without this file.
- `libsystemd.so.0` for the default build. A build without logind support is
  available with `--no-default-features`.

The `libc` dependency is included in `vendor/libc`, so Cargo can build offline.

## Build and test

```sh
cargo build --release --offline
cargo test --offline
cargo test --no-default-features --offline
```

The default build uses systemd-logind to identify the active console user,
with utmp and terminal ownership as fallbacks. For a build without logind,
use `cargo build --release --offline --no-default-features`. The optional
`elogind` feature requires `--no-default-features --features elogind` and has
not been verified.

## Usage

```text
usage: physlock-rs [-dhLlmsv] [-p MSG]
```

| Option | Effect |
| --- | --- |
| `-d` | Detach after the lock is ready. |
| `-h`, `--help` | Show usage. |
| `-l` | Lock virtual terminal switching only. |
| `-L` | Restore virtual terminal switching. |
| `-m` | Lower console printk level while locked. |
| `-s` | Disable SysRq while locked. |
| `-p MSG` | Show a message on the lock terminal. |
| `-v`, `--version` | Show the version. |

Run the locker as root only after reviewing the PAM policy and ensuring you
have independent recovery access. The `-l` and `-L` operations change terminal
switching without starting a PAM authentication session.

## Verification

See [VERIFICATION.md](VERIFICATION.md) for completed checks and known gaps. In
particular, the locker has not been tested in a live Sway session or independently
audited.

## License

lockdelve is licensed under the [MIT License](LICENSE). The vendored `libc`
crate retains its own [MIT](vendor/libc/LICENSE-MIT) or
[Apache-2.0](vendor/libc/LICENSE-APACHE) license.
