use libc::uid_t;
use std::ffi::{CStr, CString};
use std::fs;
use std::io;
use std::os::unix::fs::MetadataExt;
#[cfg(any(feature = "systemd", feature = "elogind"))]
use std::ptr;

#[cfg(all(feature = "systemd", feature = "elogind"))]
compile_error!("choose only one of systemd and elogind");

#[cfg(any(feature = "systemd", feature = "elogind"))]
#[cfg_attr(
    feature = "systemd",
    link(name = "libsystemd.so.0", kind = "dylib", modifiers = "+verbatim")
)]
#[cfg_attr(
    feature = "elogind",
    link(name = "libelogind.so.0", kind = "dylib", modifiers = "+verbatim")
)]
extern "C" {
    fn sd_get_sessions(list: *mut *mut *mut libc::c_char) -> libc::c_int;
    fn sd_session_is_active(id: *const libc::c_char) -> libc::c_int;
    fn sd_session_is_remote(id: *const libc::c_char) -> libc::c_int;
    fn sd_session_get_vt(id: *const libc::c_char, vt: *mut u32) -> libc::c_int;
    fn sd_session_get_uid(id: *const libc::c_char, uid: *mut uid_t) -> libc::c_int;
}

#[cfg(any(feature = "systemd", feature = "elogind"))]
pub fn authorize_caller(vt: u32, uid: uid_t) -> io::Result<()> {
    if uid == 0 {
        return Ok(());
    }
    // GUI applications may run under the user manager rather than a login
    // session. Authorize the owner of the active local foreground VT instead.
    if logind(vt) == Some(uid) {
        Ok(())
    } else {
        Err(io::Error::new(
            io::ErrorKind::PermissionDenied,
            "active local console must belong to the caller",
        ))
    }
}

#[cfg(not(any(feature = "systemd", feature = "elogind")))]
pub fn authorize_caller(_: u32, uid: uid_t) -> io::Result<()> {
    if uid == 0 {
        Ok(())
    } else {
        Err(io::Error::new(
            io::ErrorKind::PermissionDenied,
            "unprivileged launch requires systemd or elogind support",
        ))
    }
}

#[cfg(any(feature = "systemd", feature = "elogind"))]
fn logind(vt: u32) -> Option<uid_t> {
    let mut list = ptr::null_mut();
    let n = unsafe { sd_get_sessions(&mut list) };
    if n < 0 || list.is_null() {
        return None;
    }
    let mut result = None;
    let mut ambiguous = false;
    // libsystemd allocates one array and each entry; release all of them.
    for &session in unsafe { std::slice::from_raw_parts(list, n as usize) } {
        if session.is_null() {
            continue;
        }
        let mut number = 0;
        let mut uid = 0;
        if unsafe { sd_session_is_active(session) } > 0
            && unsafe { sd_session_is_remote(session) } == 0
            && unsafe { sd_session_get_vt(session, &mut number) } >= 0
            && vt == number
            && unsafe { sd_session_get_uid(session, &mut uid) } >= 0
        {
            ambiguous |= result.is_some_and(|previous| previous != uid);
            result = Some(uid);
        }
        unsafe { libc::free(session.cast()) };
    }
    unsafe { libc::free(list.cast()) };
    if ambiguous {
        None
    } else {
        result
    }
}
#[cfg(not(any(feature = "systemd", feature = "elogind")))]
fn logind(_: u32) -> Option<uid_t> {
    None
}

fn fixed_string(chars: &[libc::c_char]) -> Vec<u8> {
    chars
        .iter()
        .copied()
        .take_while(|&c| c != 0)
        .map(|c| c as u8)
        .collect()
}

fn utmp(vt: u32) -> Option<CString> {
    let tty = format!("tty{vt}");
    let mut name = None;
    // The program is deliberately single-threaded. libc's utmpx iterator uses
    // process-global storage; copy each value immediately.
    unsafe {
        libc::setutxent();
        loop {
            let item = libc::getutxent();
            if item.is_null() {
                break;
            }
            let item = &*item;
            if item.ut_type == libc::USER_PROCESS && fixed_string(&item.ut_line) == tty.as_bytes() {
                let u = fixed_string(&item.ut_user);
                if !u.is_empty() {
                    name = CString::new(u).ok();
                    break;
                }
            }
        }
        libc::endutxent();
    }
    name
}

pub fn user_by_uid(uid: uid_t) -> io::Result<CString> {
    // getpwuid uses static storage; this program has one thread and copies it.
    let entry = unsafe { libc::getpwuid(uid) };
    if entry.is_null() || unsafe { (*entry).pw_name.is_null() } {
        return Err(io::Error::other(format!("no local username for UID {uid}")));
    }
    Ok(unsafe { CStr::from_ptr((*entry).pw_name) }.to_owned())
}
pub fn active_user(vt: u32) -> io::Result<CString> {
    if let Some(uid) = logind(vt) {
        return user_by_uid(uid);
    }
    if let Some(user) = utmp(vt) {
        return Ok(user);
    }
    let tty = fs::metadata(format!("/dev/tty{vt}"))?;
    user_by_uid(tty.uid())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn utmp_fields_are_nul_bounded() {
        assert_eq!(
            fixed_string(&[b'a' as _, -1i8 as _, 0, b'b' as _]),
            vec![b'a', 255]
        );
        assert_eq!(fixed_string(&[b'a' as _, b'b' as _]), b"ab");
    }
}
