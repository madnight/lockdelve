use std::ffi::OsString;
use std::os::unix::ffi::{OsStrExt, OsStringExt};

pub const USAGE: &str = "usage: physlock-rs [-dhLlmsv] [-p MSG]";
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Options {
    pub detach: bool,
    pub switch: Option<bool>,
    pub mute: bool,
    pub sysrq: bool,
    pub prompt: Option<OsString>,
}
#[derive(Debug, PartialEq, Eq)]
pub enum Action {
    Help,
    Version,
    Run(Options),
}
pub fn parse(args: impl IntoIterator<Item = OsString>) -> Result<Action, &'static str> {
    let mut args = args.into_iter();
    let mut opts = Options::default();
    while let Some(arg) = args.next() {
        let bytes = arg.as_bytes();
        match bytes {
            b"--help" => return Ok(Action::Help),
            b"--version" => return Ok(Action::Version),
            b"--" if args.next().is_none() => break,
            b"--" => return Err("unexpected positional argument"),
            b if b.starts_with(b"-") && b.len() > 1 => {}
            _ => return Err("unexpected positional argument"),
        }
        let flags = bytes[1..].iter().copied().enumerate();
        for (idx, flag) in flags {
            match flag {
                b'd' => opts.detach = true,
                b'h' => return Ok(Action::Help),
                b'v' => return Ok(Action::Version),
                b'l' => opts.switch = Some(true),
                b'L' => opts.switch = Some(false),
                b'm' => opts.mute = true,
                b's' => opts.sysrq = true,
                b'p' => {
                    let tail = &bytes[idx + 2..];
                    opts.prompt = Some(if tail.is_empty() {
                        args.next().ok_or("-p requires a message")?
                    } else {
                        OsString::from_vec(tail.to_vec())
                    });
                    break;
                }
                _ => return Err("unknown option"),
            }
        }
    }
    Ok(Action::Run(opts))
}

#[cfg(test)]
mod tests {
    use super::*;
    fn p(args: &[&str]) -> Result<Action, &'static str> {
        parse(args.iter().map(OsString::from))
    }
    #[test]
    fn default_and_info() {
        assert_eq!(p(&[]), Ok(Action::Run(Options::default())));
        assert_eq!(p(&["--help"]), Ok(Action::Help));
        assert_eq!(p(&["-v"]), Ok(Action::Version));
    }
    #[test]
    fn flags_and_attached_prompt() {
        let Action::Run(o) = p(&["-dmslpmessage"]).unwrap() else {
            panic!()
        };
        assert!(o.detach && o.mute && o.sysrq);
        assert_eq!(o.switch, Some(true));
        assert_eq!(o.prompt, Some("message".into()));
    }
    #[test]
    fn last_switch_flag_wins_and_prompt_may_look_like_flag() {
        let Action::Run(o) = p(&["-lL", "-p", "-m", "--"]).unwrap() else {
            panic!()
        };
        assert_eq!(o.switch, Some(false));
        assert!(!o.mute);
        assert_eq!(o.prompt, Some("-m".into()));
    }
    #[test]
    fn rejects_bad_args() {
        for args in [&["-p"][..], &["--", "x"], &["--other"], &["-x"], &["-"]] {
            assert!(p(args).is_err());
        }
    }
}
