# Verification

The VM checks were completed on December 8, 2026 on Debian 13 x86-64 with
Rust 1.100.1, before the executable, PAM service, and user launch changes.
The release build, Rust tests, and Clippy were rerun after those changes.
The release build and Rust tests were rerun after the user-manager session fix.

| Check | Result |
| --- | --- |
| Release build, systemd enabled | Pass after changes |
| Rust tests, systemd enabled | 11 passed after changes |
| Rust tests, no default features | 11 passed after changes |
| Clippy with warnings denied, both configurations | Pass after changes |
| QEMU, Debian 6.12.118, Linux-PAM | Pass before changes; not rerun |
| Host installation | Binary matches the release build; root:root, mode 4755 |

The isolated VM exercised detached readiness, switch-only control, rejection
of a wrong password, restoration of the original VT and switching after the
correct password, restoration of SysRq and printk settings, and keeping the
lock in place when PAM denied the account despite a correct password.
It also confirmed that a second instance could not release a running lock.
The smoke test used a synthetic user and an isolated guest PAM configuration.

Not independently verified: live lock and unlock in Sway, Arch PAM
authentication, an elogind build, suspend and resume, hotplug, concurrent
getty activity, or behavior across different kernels, VTs and graphics stacks.
The VM exercised TTY ownership as the identity fallback, not an actual
systemd-logind session. The source has not had an independent security audit.

On the host, `/usr/local/bin/lockdelve` is root-owned with mode 4755 and its
checksum matches the release build. `/etc/pam.d/lockdelve` is root-owned with
mode 644. The user reports that regular-user launch works after the session
authorization fix.
