# Verification run on 2026-12-09

Base: public Lockdelve commit `393b3efc37b206a9e694bef8247d31ba99c403e4`.

- Rust 1.100.1, Debian x86-64: release build passed. All 14 Rust tests
  passed with default features and all 14 passed without default features.
  Formatting and patch checks passed.
- Anneal 0.2.0-alpha.16: Lean elaboration and kernel replay succeeded with
  zero `sorry` for `launch_permitted`, `lock_ready`, and `attempt_accepted`.
  Each proof rejected a separately altered Rust policy.
- **Not a clean Anneal assurance result.** The workspace could not start
  Anneal's Bubblewrap or Landlock containment. The runs above were diagnostic
  runs with `--allow-unsandboxed-elaboration`; Anneal labeled all three
  receipts `tainted_selected_unit_verified`. The checked-in runner does
  not pass that option. Re-run it on a supported Linux host for clean
  selected-unit receipts.
- This change was not re-tested under QEMU, Arch PAM, or Sway. The proofs
  check decisions over Boolean inputs, not the PAM or VT code that produces
  them. No binary was installed.
