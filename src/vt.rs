use libc::{c_int, c_ulong};
use std::fs::{File, OpenOptions};
use std::io::{self, Write};
use std::os::fd::{AsRawFd, RawFd};
use std::os::unix::fs::{FileTypeExt, MetadataExt, OpenOptionsExt};
use std::time::{Duration, Instant};

const VT_OPENQRY: c_ulong = 0x5600;
const VT_GETSTATE: c_ulong = 0x5603;
const VT_ACTIVATE: c_ulong = 0x5606;
const VT_DISALLOCATE: c_ulong = 0x5608;
const VT_LOCKSWITCH: c_ulong = 0x560B;
const VT_UNLOCKSWITCH: c_ulong = 0x560C;
const VT_MAX: u32 = 63;
const WAIT: Duration = Duration::from_secs(5);

#[derive(Default)]
#[repr(C)]
struct VtState {
    active: u16,
    signal: u16,
    state: u16,
}

fn context(operation: &str, err: io::Error) -> io::Error {
    io::Error::new(err.kind(), format!("{operation}: {err}"))
}

pub fn retry(mut call: impl FnMut() -> c_int) -> io::Result<c_int> {
    loop {
        let v = call();
        if v >= 0 {
            return Ok(v);
        }
        let err = io::Error::last_os_error();
        if err.kind() != io::ErrorKind::Interrupted {
            return Err(err);
        }
    }
}

fn tty(number: u32) -> io::Result<File> {
    let path = format!("/dev/tty{number}");
    let file = OpenOptions::new()
        .read(true)
        .write(true)
        .custom_flags(libc::O_NOCTTY | libc::O_NOFOLLOW)
        .open(&path)?;
    let m = file.metadata()?;
    if !m.file_type().is_char_device()
        || libc::major(m.rdev()) != 4
        || libc::minor(m.rdev()) != number
    {
        return Err(io::Error::other(format!(
            "{path} is not the expected Linux console device"
        )));
    }
    Ok(file)
}

pub struct Console(File);
impl Console {
    pub fn open() -> io::Result<Self> {
        tty(0).map(Self)
    }
    pub fn current(&self) -> io::Result<u32> {
        let mut state = VtState::default();
        retry(|| unsafe { libc::ioctl(self.0.as_raw_fd(), VT_GETSTATE as _, &mut state) })
            .map_err(|e| context("VT_GETSTATE", e))?;
        let n = u32::from(state.active);
        if !(1..=VT_MAX).contains(&n) {
            return Err(io::Error::other("invalid foreground VT"));
        }
        Ok(n)
    }
    fn available(&self) -> io::Result<u32> {
        let mut n: c_int = -1;
        retry(|| unsafe { libc::ioctl(self.0.as_raw_fd(), VT_OPENQRY as _, &mut n) })
            .map_err(|e| context("VT_OPENQRY", e))?;
        let n = n as u32;
        if !(1..=VT_MAX).contains(&n) {
            return Err(io::Error::other("no unused virtual console"));
        }
        Ok(n)
    }
    fn action(&self, req: c_ulong, arg: c_ulong, name: &str) -> io::Result<()> {
        retry(|| unsafe { libc::ioctl(self.0.as_raw_fd(), req as _, arg) })
            .map(|_| ())
            .map_err(|e| context(name, e))
    }
    pub fn switch_lock(&self, lock: bool) -> io::Result<()> {
        let (req, name) = if lock {
            (VT_LOCKSWITCH, "VT_LOCKSWITCH")
        } else {
            (VT_UNLOCKSWITCH, "VT_UNLOCKSWITCH")
        };
        self.action(req, 0, name)
    }
    fn activate(&self, n: u32) -> io::Result<()> {
        self.action(VT_ACTIVATE, n.into(), "VT_ACTIVATE")
    }
    fn wait_for(&self, n: u32) -> io::Result<()> {
        let deadline = Instant::now() + WAIT;
        while self.current()? != n {
            if Instant::now() >= deadline {
                return Err(io::Error::new(
                    io::ErrorKind::TimedOut,
                    format!("VT {n} did not activate"),
                ));
            }
            std::thread::sleep(Duration::from_millis(25));
        }
        Ok(())
    }
}

pub struct LockConsole<'a> {
    console: &'a Console,
    original: u32,
    number: u32,
    file: Option<File>,
    term: libc::termios,
    moved: bool,
    kernel_locked: bool,
}

impl<'a> LockConsole<'a> {
    pub fn prepare(console: &'a Console, original: u32) -> io::Result<Self> {
        let number = console.available()?;
        if number == original {
            return Err(io::Error::other("refusing to lock on the original VT"));
        }
        let file = tty(number)?;
        // Refuse an apparently allocated, user-owned console.
        if file.metadata()?.uid() != 0 {
            return Err(io::Error::other("unused VT is not root-owned"));
        }
        let mut term = std::mem::MaybeUninit::uninit();
        retry(|| unsafe { libc::tcgetattr(file.as_raw_fd(), term.as_mut_ptr()) })?;
        let term = unsafe { term.assume_init() };
        Ok(Self {
            console,
            original,
            number,
            file: Some(file),
            term,
            moved: false,
            kernel_locked: false,
        })
    }
    fn fd(&self) -> RawFd {
        self.file
            .as_ref()
            .expect("lock console is open")
            .as_raw_fd()
    }
    pub fn enter(&mut self, latched: &mut bool) -> io::Result<()> {
        let mut safe = self.term;
        safe.c_iflag &= !libc::IXON;
        safe.c_lflag &= !(libc::ECHO | libc::ECHONL | libc::ISIG | libc::IEXTEN);
        retry(|| unsafe { libc::tcsetattr(self.fd(), libc::TCSAFLUSH, &safe) })?;
        if self.console.current()? != self.original {
            return Err(io::Error::other("foreground VT changed during setup"));
        }
        self.console.activate(self.number)?;
        self.moved = true;
        self.console.wait_for(self.number)?;
        self.console.switch_lock(true)?;
        self.kernel_locked = true;
        *latched = true;
        let lock_console_active = self.console.current()? == self.number;
        if !crate::verification_policy::lock_ready(lock_console_active, self.kernel_locked) {
            return Err(io::Error::other(
                "foreground VT changed before switching was blocked; recovery required",
            ));
        }
        for fd in [0, 1, 2] {
            retry(|| unsafe { libc::dup2(self.fd(), fd) })?;
        }
        // Keep only this object's descriptor as the handle we close explicitly;
        // the process's three stdio descriptors are closed after authentication.
        Ok(())
    }
    pub fn unlock(mut self) -> io::Result<()> {
        // Only the authenticated path calls this. Unlock errors preserve the
        // kernel latch; a trusted administrator may recover with -L.
        let restore = self.restore_terminal(true);
        self.console.switch_lock(false)?;
        self.kernel_locked = false;
        // Close stdio duplicates before deallocation. A saved diagnostic fd
        // remains available for reporting to the original caller.
        for fd in [0, 1, 2] {
            unsafe { libc::close(fd) };
        }
        let back = self.return_to_original();
        restore.and(back)
    }
    fn restore_terminal(&mut self, clear: bool) -> io::Result<()> {
        let Some(file) = self.file.as_mut() else {
            return Ok(());
        };
        if clear {
            let _ = file.write_all(b"\x1b[H\x1b[J");
        }
        retry(|| unsafe { libc::tcsetattr(file.as_raw_fd(), libc::TCSAFLUSH, &self.term) })
            .map(|_| ())
    }
    fn return_to_original(&mut self) -> io::Result<()> {
        if self.moved {
            self.console.activate(self.original)?;
            self.console.wait_for(self.original)?;
            self.moved = false;
        }
        if self.file.take().is_some() {
            self.console
                .action(VT_DISALLOCATE, self.number.into(), "VT_DISALLOCATE")?;
        }
        Ok(())
    }
}

impl Drop for LockConsole<'_> {
    fn drop(&mut self) {
        if !self.kernel_locked {
            let _ = self.restore_terminal(false);
            let _ = self.return_to_original();
        }
    }
}

pub fn process_lock() -> io::Result<File> {
    let file = OpenOptions::new()
        .read(true)
        .write(true)
        .create(true)
        .truncate(false)
        .mode(0o600)
        .custom_flags(libc::O_NOFOLLOW)
        .open("/run/lockdelve.lock")?;
    let info = file.metadata()?;
    if !info.is_file() || info.uid() != 0 || info.mode() & 0o077 != 0 || info.nlink() != 1 {
        return Err(io::Error::other("untrusted process lock file"));
    }
    retry(|| unsafe { libc::flock(file.as_raw_fd(), libc::LOCK_EX | libc::LOCK_NB) })
        .map_err(|e| context("another lockdelve operation may be active", e))?;
    Ok(file)
}
