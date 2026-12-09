#![cfg(target_os = "linux")]

mod cli;
mod pam;
mod session;
mod sysctl;
mod verification_policy;
mod vt;

use cli::{Action, Options};
use std::cell::Cell;
use std::ffi::CStr;
use std::fs::{self, File};
use std::io::{self, Read, Write};
use std::os::fd::FromRawFd;
use std::os::unix::ffi::OsStrExt;
use std::os::unix::fs::MetadataExt;
use std::process::ExitCode;
use std::time::Duration;

fn retry_delay() {
    std::thread::sleep(Duration::from_secs(1));
}

#[derive(Default)]
struct Attempts {
    root: bool,
    failures: u8,
}
impl Attempts {
    fn failed(&mut self, distinct_root: bool) {
        if distinct_root {
            self.failures += 1;
            if self.failures >= if self.root { 1 } else { 3 } {
                self.root = !self.root;
                self.failures = 0;
            }
        }
    }
}

fn authenticate(user: &CStr, root: &CStr) -> io::Result<()> {
    let distinct_root = user != root;
    let mut tries = Attempts::default();
    loop {
        let as_root = !distinct_root || tries.root;
        let name = if as_root { root } else { user };
        if as_root {
            print!("{}: ", name.to_string_lossy());
            io::stdout().flush()?;
        }
        match pam::authenticate(name) {
            Ok(true) => return Ok(()),
            Ok(false) => eprintln!("Authentication failed"),
            Err(e) => eprintln!("Authentication unavailable: {e}"),
        }
        tries.failed(distinct_root);
        retry_delay();
    }
}

fn ensure_safe_process(opts: &Options) -> io::Result<()> {
    if unsafe { libc::geteuid() } != 0 {
        return Err(io::Error::new(
            io::ErrorKind::PermissionDenied,
            "effective root privileges are required",
        ));
    }
    let caller_is_root = unsafe { libc::getuid() } == 0;
    if !verification_policy::launch_permitted(caller_is_root, opts.switch.is_some()) {
        return Err(io::Error::new(
            io::ErrorKind::PermissionDenied,
            "switch-only controls require a root caller",
        ));
    }
    for fd in [0, 1, 2] {
        vt::retry(|| unsafe { libc::fcntl(fd, libc::F_GETFD) })?;
    }
    vt::retry(|| unsafe {
        libc::prctl(
            libc::PR_SET_DUMPABLE,
            0 as libc::c_ulong,
            0 as libc::c_ulong,
            0 as libc::c_ulong,
            0 as libc::c_ulong,
        )
    })?;
    let limit = libc::rlimit {
        rlim_cur: 0,
        rlim_max: 0,
    };
    vt::retry(|| unsafe { libc::setrlimit(libc::RLIMIT_CORE, &limit) })?;
    Ok(())
}

fn ignore_lock_signals() -> io::Result<()> {
    for number in [
        libc::SIGHUP,
        libc::SIGINT,
        libc::SIGQUIT,
        libc::SIGTERM,
        libc::SIGUSR1,
        libc::SIGUSR2,
    ] {
        let mut sa: libc::sigaction = unsafe { std::mem::zeroed() };
        sa.sa_sigaction = libc::SIG_IGN;
        unsafe { libc::sigemptyset(&mut sa.sa_mask) };
        vt::retry(|| unsafe { libc::sigaction(number, &sa, std::ptr::null_mut()) })?;
    }
    Ok(())
}

fn check_pam_policy() -> io::Result<()> {
    let dir = fs::symlink_metadata("/etc/pam.d")?;
    let policy = fs::symlink_metadata("/etc/pam.d/lockdelve")
        .map_err(|e| io::Error::new(e.kind(), format!("/etc/pam.d/lockdelve: {e}")))?;
    if !dir.is_dir()
        || !policy.is_file()
        || dir.uid() != 0
        || policy.uid() != 0
        || (dir.mode() | policy.mode()) & 0o022 != 0
    {
        return Err(io::Error::other(
            "PAM service and directory must be root-owned and not writable by group or others",
        ));
    }
    Ok(())
}

fn operate(opts: &Options, mut ready: Option<File>) -> io::Result<()> {
    let _exclusive = vt::process_lock()?;
    let console = vt::Console::open()?;
    if let Some(switch) = opts.switch {
        return console.switch_lock(switch);
    }
    let original = console.current()?;
    let caller_uid = unsafe { libc::getuid() };
    session::authorize_caller(original, caller_uid)?;
    // Require explicit service policy; do not silently fall back to PAM "other".
    check_pam_policy()?;

    ignore_lock_signals()?;
    let user = if caller_uid == 0 {
        session::active_user(original)?
    } else {
        session::user_by_uid(caller_uid)?
    };
    let root = session::user_by_uid(0)?;
    let latched = Cell::new(false);
    let mut sysrq = opts
        .sysrq
        .then(|| sysctl::Setting::change("/proc/sys/kernel/sysrq", 0, &latched))
        .transpose()?;
    let mut printk = opts
        .mute
        .then(|| sysctl::Setting::change("/proc/sys/kernel/printk", 1, &latched))
        .transpose()?;
    let mut lock = vt::LockConsole::prepare(&console, original)?;
    let mut locked = false;
    let entered = lock.enter(&mut locked);
    latched.set(locked);
    entered?;

    if let Some(mut out) = ready.take() {
        // Losing the parent must not unlock an already locked console.
        let _ = out.write_all(&[1]);
    }
    if let Some(prompt) = &opts.prompt {
        // A caller-supplied message must not inject terminal control sequences.
        let message = String::from_utf8_lossy(prompt.as_os_str().as_bytes());
        let safe: String = message.chars().filter(|c| !c.is_control()).collect();
        if !safe.is_empty() {
            println!("{safe}\n");
        }
    }
    authenticate(&user, &root)?;

    // Once authenticated, make a best effort to restore both independent
    // kernel settings even if one of them fails.
    latched.set(false);
    let a = sysrq.as_mut().map_or(Ok(()), sysctl::Setting::restore);
    let b = printk.as_mut().map_or(Ok(()), sysctl::Setting::restore);
    let c = lock.unlock();
    a.and(b).and(c)
}

fn dispatch(opts: &Options) -> io::Result<()> {
    // Save diagnostics before the console takes over stdin, stdout and stderr.
    let fd = vt::retry(|| unsafe { libc::fcntl(2, libc::F_DUPFD_CLOEXEC, 3) }).map_err(|e| {
        eprintln!("lockdelve: {e}");
        e
    })?;
    let mut diagnostics = unsafe { File::from_raw_fd(fd) };
    let run = || -> io::Result<()> {
        ensure_safe_process(opts)?;
        if !opts.detach || opts.switch.is_some() {
            return operate(opts, None);
        }

        // No worker threads exist when forking. The parent returns success only
        // when the child confirms that the fresh VT and kernel latch are ready.
        let mut pipe = [-1; 2];
        vt::retry(|| unsafe { libc::pipe2(pipe.as_mut_ptr(), libc::O_CLOEXEC) })?;
        let mut read = unsafe { File::from_raw_fd(pipe[0]) };
        let write = unsafe { File::from_raw_fd(pipe[1]) };
        let pid = vt::retry(|| unsafe { libc::fork() })?;
        if pid == 0 {
            drop(read);
            vt::retry(|| unsafe { libc::setsid() })?;
            return operate(opts, Some(write));
        }
        drop(write);
        let mut result = [0];
        if read.read_exact(&mut result).is_ok() && result == [1] {
            return Ok(());
        }
        let _ = vt::retry(|| unsafe { libc::waitpid(pid, std::ptr::null_mut(), 0) });
        Err(io::Error::other(
            "detached locker did not confirm readiness",
        ))
    };
    let result = run();
    if let Err(e) = &result {
        let _ = writeln!(diagnostics, "lockdelve: {e}");
    }
    result
}

fn main() -> ExitCode {
    match cli::parse(std::env::args_os().skip(1)) {
        Ok(Action::Help) => {
            println!("{}", cli::USAGE);
            ExitCode::SUCCESS
        }
        Ok(Action::Version) => {
            println!("lockdelve {}", env!("CARGO_PKG_VERSION"));
            ExitCode::SUCCESS
        }
        Ok(Action::Run(opts)) => match dispatch(&opts) {
            Ok(()) => ExitCode::SUCCESS,
            Err(_) => ExitCode::FAILURE,
        },
        Err(e) => {
            eprintln!("lockdelve: {e}\n{}", cli::USAGE);
            ExitCode::FAILURE
        }
    }
}

#[cfg(test)]
mod tests {
    use super::Attempts;
    #[test]
    fn root_attempts_follow_three_failed_user_attempts() {
        let mut a = Attempts::default();
        for n in 1..=3 {
            assert!(!a.root);
            a.failed(true);
            assert_eq!(a.root, n == 3);
        }
        a.failed(true);
        assert!(!a.root);
        assert_eq!(a.failures, 0);
    }
    #[test]
    fn no_redundant_root_fallback() {
        let mut a = Attempts::default();
        for _ in 0..300 {
            a.failed(false);
        }
        assert!(!a.root);
        assert_eq!(a.failures, 0);
    }
}
