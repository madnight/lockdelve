// Keep these decisions in Anneal's standalone, pointer-free scalar subset.

pub fn launch_permitted(caller_is_root: bool, switch_only: bool) -> bool {
    caller_is_root | !switch_only
}

pub fn lock_ready(lock_console_active: bool, switching_blocked: bool) -> bool {
    lock_console_active & switching_blocked
}

pub fn attempt_accepted(password_accepted: bool, account_accepted: bool) -> bool {
    password_accepted & account_accepted
}
