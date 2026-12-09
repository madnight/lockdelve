use libc::{c_char, c_int, c_void};
use std::ffi::{CStr, CString};
use std::{io, ptr};

const SUCCESS: c_int = 0;
const REFRESH_CRED: c_int = 0x10;
#[repr(C)]
struct Message {
    style: c_int,
    text: *const c_char,
}
#[repr(C)]
struct Response {
    text: *mut c_char,
    ret: c_int,
}
type ConversationFn =
    unsafe extern "C" fn(c_int, *mut *const Message, *mut *mut Response, *mut c_void) -> c_int;
#[repr(C)]
struct Conversation {
    callback: ConversationFn,
    data: *mut c_void,
}

// Linux-PAM stable SONAMEs. Verbatim links also work without development symlinks.
#[link(name = "libpam.so.0", kind = "dylib", modifiers = "+verbatim")]
extern "C" {
    fn pam_start(
        service: *const c_char,
        user: *const c_char,
        conversation: *const Conversation,
        handle: *mut *mut c_void,
    ) -> c_int;
    fn pam_authenticate(handle: *mut c_void, flags: c_int) -> c_int;
    fn pam_acct_mgmt(handle: *mut c_void, flags: c_int) -> c_int;
    fn pam_setcred(handle: *mut c_void, flags: c_int) -> c_int;
    fn pam_end(handle: *mut c_void, status: c_int) -> c_int;
}
#[link(name = "libpam_misc.so.0", kind = "dylib", modifiers = "+verbatim")]
extern "C" {
    fn misc_conv(
        n: c_int,
        m: *mut *const Message,
        r: *mut *mut Response,
        data: *mut c_void,
    ) -> c_int;
}

struct Pam {
    handle: *mut c_void,
    status: c_int,
    // Keep storage alive until pam_end, even if the implementation borrows it.
    _conversation: Box<Conversation>,
    _user: CString,
}
impl Pam {
    fn start(user: &CStr) -> io::Result<Self> {
        let user = user.to_owned();
        let conversation = Box::new(Conversation {
            callback: misc_conv,
            data: ptr::null_mut(),
        });
        let mut handle = ptr::null_mut();
        let status = unsafe {
            pam_start(
                c"lockdelve".as_ptr(),
                user.as_ptr(),
                &*conversation,
                &mut handle,
            )
        };
        if status != SUCCESS || handle.is_null() {
            return Err(io::Error::other(format!("pam_start failed ({status})")));
        }
        Ok(Self {
            handle,
            status,
            _conversation: conversation,
            _user: user,
        })
    }
}
impl Drop for Pam {
    fn drop(&mut self) {
        unsafe { pam_end(self.handle, self.status) };
    }
}

pub fn authenticate(user: &CStr) -> io::Result<bool> {
    let mut pam = Pam::start(user)?;
    pam.status = unsafe { pam_authenticate(pam.handle, 0) };
    let password_accepted = pam.status == SUCCESS;
    if !password_accepted {
        return Ok(false);
    }
    // Both results belong to this fresh PAM handle and this attempt.
    pam.status = unsafe { pam_acct_mgmt(pam.handle, 0) };
    if !crate::verification_policy::attempt_accepted(password_accepted, pam.status == SUCCESS) {
        return Ok(false);
    }
    // Upstream treats refresh as best-effort; authorization comes from the two
    // calls above, not from refresh. There is no session to open or close.
    pam.status = unsafe { pam_setcred(pam.handle, REFRESH_CRED) };
    Ok(true)
}
