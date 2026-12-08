# Verification

Checked on December 8, 2026 on Debian 13 x86-64 with Rust 1.100.1.

| Check | Result |
| --- | --- |
| Release build, systemd enabled | Pass |
| Rust tests, systemd enabled | 11 passed |
| Rust tests, no default features | 11 passed |
| Clippy with warnings denied, both configurations | Pass |
| QEMU, Debian 6.12.118, Linux-PAM | Pass |

The isolated VM exercised detached readiness, switch-only control, rejection
of a wrong password, restoration of the original VT and switching after the
correct password, restoration of SysRq and printk settings, and keeping the
lock in place when PAM denied the account despite a correct password.
It also confirmed that a second instance could not release a running lock.
The smoke test used a synthetic user and an isolated guest PAM configuration.

Not verified: a live Sway session, Arch's PAM policy, an elogind build, suspend
and resume, hotplug, concurrent getty activity, or behavior across different
kernels, VTs and graphics stacks. The VM exercised TTY ownership as the
identity fallback, not an actual systemd-logind session. The source has not
had an independent security audit. It was not installed on the host or on the
user's computer.
