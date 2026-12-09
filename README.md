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

## Formal verification with Anneal

[Anneal](https://github.com/google/anneal) captures Rust's intermediate
representation and checks a Lean 4 proof against it. The verification target
is the same dependency-free Rust module used by the executable, not a second
implementation of its decisions.

The three selected functions under `src/verification_policy.rs` have
independent Boolean specifications and a shared Lean proof that exhausts the
four possible inputs to each function:

| Property | What the proof checks | What it assumes |
| --- | --- | --- |
| Root-only console controls | A non-root caller is denied switch-only mode, even if the executable is running with elevated privileges. | The entry point supplies the real UID from `getuid()` and enforces the decision before dispatch. |
| No premature lock confirmation | The readiness decision is true only when the lock console is active and Linux has accepted the request to block console switching. | The VT layer supplies both observations after acquiring the switching block; a readiness message is sent only after that layer succeeds. |
| Both checks required to unlock | A normal unlock decision accepts only a successful password check and a successful account check. | The PAM adapter supplies both results from the same fresh handle and attempt; the normal release path requires a successful result. |

On x86-64 Linux, using the toolchain installed by Anneal's
[alpha guide](https://github.com/google/anneal/blob/anneal-v0.2.0-alpha.16/docs/alpha.md):

```sh
cargo install cargo-anneal --version '=0.2.0-alpha.16' --locked
cargo anneal setup
python3 verification/anneal/verify.py --receipts /tmp/lockdelve-anneal-receipts
```

Choose a fresh receipts directory for each run. These are selected-function
proofs; a successful run is not whole-binary verification. PAM, Linux console
operations, the enforcement call sites, and privileged recovery still require
code review and integration testing. Anneal and Lean are not runtime
dependencies and do not ship in the Lockdelve binary.
