use std::cell::Cell;
use std::fs::{self, OpenOptions};
use std::io::{self, Write};

fn first_int(value: &str) -> io::Result<i32> {
    value
        .split_whitespace()
        .next()
        .and_then(|s| s.parse().ok())
        .ok_or_else(|| io::Error::other("invalid sysctl value"))
}

fn write(path: &str, value: &str) -> io::Result<()> {
    OpenOptions::new()
        .write(true)
        .open(path)?
        .write_all(value.as_bytes())
}

pub struct Setting<'a> {
    path: &'static str,
    original: Option<String>,
    latched: &'a Cell<bool>,
}
impl<'a> Setting<'a> {
    pub fn change(path: &'static str, ceiling: i32, latched: &'a Cell<bool>) -> io::Result<Self> {
        let old = fs::read_to_string(path)?;
        let mut setting = Self {
            path,
            original: None,
            latched,
        };
        if first_int(&old)? > ceiling {
            setting.original = Some(old);
            write(path, &format!("{ceiling}\n"))?;
        }
        Ok(setting)
    }
    pub fn restore(&mut self) -> io::Result<()> {
        if let Some(old) = &self.original {
            write(self.path, old)?;
            self.original = None;
        }
        Ok(())
    }
}
impl Drop for Setting<'_> {
    fn drop(&mut self) {
        if !self.latched.get() {
            let _ = self.restore();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn parses_kernel_values() {
        assert_eq!(first_int("7\t4\t1\t7\n").unwrap(), 7);
        assert_eq!(first_int("0\n").unwrap(), 0);
        assert!(first_int("n/a").is_err());
        assert!(first_int("").is_err());
    }
}
