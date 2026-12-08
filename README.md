# lockdelve

lockdelve is a Linux virtual console locker written in Rust. The Cargo package
builds an executable named `lockdelve`. It switches to a separate virtual
terminal and uses the `lockdelve` Linux-PAM service to authenticate before
restoring the original terminal.

## Requirements

- Linux virtual consoles and Linux-PAM (`libpam.so.0` and `libpam_misc.so.0`).
- Root privileges for console changes, through root invocation or a root-owned
  setuid installation in a root-owned directory.
- A reviewed, root-owned `/etc/pam.d/lockdelve` policy for normal locking.
  The policy and `/etc/pam.d` must not be writable by group or others.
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

## Run as a regular user

After reviewing the build and PAM policy, install the executable into a
root-owned directory with setuid root permissions:

```sh
sudo install -o root -g root -m 4755 target/release/lockdelve /usr/local/bin/lockdelve
```

A regular user can then launch `/usr/local/bin/lockdelve` when their UID owns
the active local console, including from a process started by their systemd
user manager. A process with that UID outside the console session can also
request a lock. This requires the `systemd` or `elogind` build feature; the
build without either feature still requires a root caller. The `-l` and
`-L` switch-only controls always require a root caller because they do not
authenticate through PAM. Keep the setuid copy in a root-owned directory;
Cargo's `target` directory is user-writable.

## Usage

```text
usage: lockdelve [-dhLlmsv] [-p MSG]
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

Review the PAM policy and ensure you have independent recovery access before
locking. The `-l` and `-L` operations change terminal switching without
starting a PAM authentication session.

## Verification

See [VERIFICATION.md](VERIFICATION.md) for completed checks and known gaps. In
particular, the locker has not been tested in a live Sway session or independently
audited.

## License

lockdelve is licensed under the [MIT License](LICENSE). The vendored `libc`
crate retains its own [MIT](vendor/libc/LICENSE-MIT) or
[Apache-2.0](vendor/libc/LICENSE-APACHE) license.
