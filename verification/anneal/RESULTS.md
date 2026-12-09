# Verification results

On December 9, 2026, all three Anneal checks passed with the sandbox enabled. Lean 4 checked the proofs for these Rust decisions:

- Only a root caller can invoke emergency recovery.
- The locker reports success only after the password console is active and VT switching is blocked.
- Normal unlock requires both PAM checks to succeed.

These proofs cover the three Rust decisions, not the Linux or PAM integration.
