use std::{
    fs::File,
    io::{self, Write},
    mem::MaybeUninit,
    os::fd::{AsRawFd, FromRawFd, RawFd},
};

use super::{LineEditor, Step, Terminal, Zeroizing};

struct Tty(File);

pub fn open() -> Option<Box<dyn Terminal>> {
    // SAFETY: the path is NUL-terminated and these flags need no mode argument.
    let fd = unsafe { libc::open(c"/dev/tty".as_ptr(), libc::O_RDWR | libc::O_CLOEXEC) };
    if fd < 0 {
        return None;
    }
    // SAFETY: open returned a fresh owned descriptor; File closes it exactly once.
    Some(Box::new(Tty(unsafe { File::from_raw_fd(fd) })))
}

/// A terminal's mode as it was when [`TerminalMode::save`] read it, which
/// [`TerminalMode::restore`] sets again (design R-28). The saving and the
/// restoring are the only places the factory login's sign-in touches the
/// terminal's termios, so that they stay here.
pub struct TerminalMode {
    fd: RawFd,
    saved: libc::termios,
}

impl TerminalMode {
    /// Reads the mode of the terminal `terminal` is open on. `terminal` must
    /// stay open for as long as the mode may be restored.
    pub fn save(terminal: &File) -> io::Result<TerminalMode> {
        let fd = terminal.as_raw_fd();
        let mut saved = MaybeUninit::uninit();
        // SAFETY: fd is open and saved points to writable termios storage.
        if unsafe { libc::tcgetattr(fd, saved.as_mut_ptr()) } != 0 {
            return Err(io::Error::last_os_error());
        }
        Ok(TerminalMode {
            fd,
            // SAFETY: tcgetattr succeeded and initialized saved.
            saved: unsafe { saved.assume_init() },
        })
    }

    /// Sets the saved mode again, now. It may be called any number of times.
    pub fn restore(&self) -> io::Result<()> {
        set_mode(self.fd, libc::TCSANOW, &self.saved)
    }
}

/// Restores a [`TerminalMode`] when it goes out of scope, on every path.
struct RestoreMode(TerminalMode);

fn set_mode(fd: RawFd, action: libc::c_int, mode: &libc::termios) -> io::Result<()> {
    loop {
        // SAFETY: the caller keeps fd open; mode points to initialized termios.
        if unsafe { libc::tcsetattr(fd, action, mode) } == 0 {
            return Ok(());
        }
        let error = io::Error::last_os_error();
        if error.kind() != io::ErrorKind::Interrupted {
            return Err(error);
        }
    }
}

impl Drop for RestoreMode {
    fn drop(&mut self) {
        let _ = self.0.restore();
    }
}

impl Terminal for Tty {
    fn write(&mut self, text: &str) -> io::Result<()> {
        self.0.write_all(text.as_bytes())
    }

    fn ask(&mut self, prompt: &str, echo: bool) -> io::Result<Option<Zeroizing<String>>> {
        let fd = self.0.as_raw_fd();
        let saved = TerminalMode::save(&self.0)?;
        let mut reading = saved.saved;
        let _restore = RestoreMode(saved);
        reading.c_lflag &= !(libc::ICANON | libc::ECHO | libc::ISIG);
        reading.c_cc[libc::VMIN] = 1;
        reading.c_cc[libc::VTIME] = 0;
        set_mode(fd, libc::TCSAFLUSH, &reading)?;
        self.write(prompt)?;

        let mut editor = LineEditor::new(echo);
        let mut byte = Zeroizing::new([0u8; 1]);
        loop {
            // SAFETY: fd remains open; byte has space for the single requested byte.
            let read = unsafe { libc::read(fd, byte.as_mut_ptr().cast(), 1) };
            if read < 0 {
                let error = io::Error::last_os_error();
                if error.kind() == io::ErrorKind::Interrupted {
                    continue;
                }
                return Err(error);
            }
            match if read == 0 {
                Step::Cancel
            } else {
                editor.feed(byte[0])
            } {
                Step::Pending(bytes) => self.0.write_all(&bytes)?,
                Step::Cancel => {
                    self.write("\n")?;
                    return Ok(None);
                }
                Step::Done => {
                    self.write("\n")?;
                    let line = editor.finish();
                    if line.is_none() {
                        self.write("Input is not valid UTF-8; cancelled.\n")?;
                    }
                    return Ok(line);
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use std::{fs::File, os::fd::FromRawFd};

    use super::TerminalMode;

    /// The saved mode is the one that comes back, however often the terminal
    /// was changed in between, and a file that is no terminal is refused.
    #[test]
    fn a_terminal_mode_is_restored_as_it_was_saved() {
        let (mut master, mut slave) = (0, 0);
        // SAFETY: openpty fills the two descriptors it is given and takes
        // null for the name, the mode and the size. The mode and the size are
        // `*mut` on Apple and `*const` on Linux, which a `*mut` null fits.
        let opened = unsafe {
            libc::openpty(
                &mut master,
                &mut slave,
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                std::ptr::null_mut(),
            )
        };
        assert_eq!(opened, 0, "a pseudo-terminal can be made");
        // SAFETY: openpty returned two fresh descriptors; each File owns one.
        let (_master, terminal) = unsafe { (File::from_raw_fd(master), File::from_raw_fd(slave)) };

        let local_flags = |terminal: &File| {
            use std::os::fd::AsRawFd;
            let mut mode = std::mem::MaybeUninit::uninit();
            // SAFETY: the descriptor is open and the storage is writable.
            assert_eq!(
                unsafe { libc::tcgetattr(terminal.as_raw_fd(), mode.as_mut_ptr()) },
                0
            );
            // SAFETY: tcgetattr initialized it.
            let flags = unsafe { mode.assume_init() }.c_lflag;
            // Darwin's kernel sets PENDIN when ICANON is switched back on,
            // so a restored mode carries it; it is not part of the mode.
            #[cfg(target_os = "macos")]
            const NOT_THE_MODE: libc::tcflag_t = libc::PENDIN;
            #[cfg(not(target_os = "macos"))]
            const NOT_THE_MODE: libc::tcflag_t = 0;
            flags & !NOT_THE_MODE
        };
        let saved = TerminalMode::save(&terminal).unwrap();
        let before = local_flags(&terminal);
        for _ in 0..2 {
            use std::os::fd::AsRawFd;
            let mut raw = std::mem::MaybeUninit::uninit();
            // SAFETY: as above; cfmakeraw only writes the termios it is given.
            let changed = unsafe {
                assert_eq!(libc::tcgetattr(terminal.as_raw_fd(), raw.as_mut_ptr()), 0);
                let mut raw = raw.assume_init();
                libc::cfmakeraw(&mut raw);
                libc::tcsetattr(terminal.as_raw_fd(), libc::TCSANOW, &raw)
            };
            assert_eq!(changed, 0);
            assert_ne!(local_flags(&terminal), before, "the mode was changed");
            saved.restore().unwrap();
            assert_eq!(local_flags(&terminal), before, "the mode is back");
        }

        let not_a_terminal = File::open("/dev/null").unwrap();
        assert!(TerminalMode::save(&not_a_terminal).is_err());
    }
}
