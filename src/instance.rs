//! One GitDesk at a time: a later launch hands its folder or link to the GitDesk already
//! running and quits. The first launch listens on a loopback port it records, with a token,
//! in the settings directory, so only the same user's launches are taken.

use std::io::{Read, Write};
use std::net::{Ipv4Addr, Shutdown, TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::time::Duration;

/// What a launch asks of GitDesk.
#[derive(Debug, PartialEq)]
pub enum Arrival {
    Link(String),
    Folder(PathBuf),
    /// Nothing but the window.
    Show,
}

const FILE: &str = "instance";
/// Held by the running GitDesk for as long as it runs. The system lets go of it when the
/// process ends, even in a crash, so a record left by a GitDesk that has ended is known as
/// such without trying its port, which on Windows takes a second when nothing listens.
const LOCK: &str = "instance.lock";
/// The running GitDesk's answer once it has taken a launch.
const TAKEN: &str = "taken";

fn lock_file(dir: &Path) -> std::io::Result<std::fs::File> {
    std::fs::OpenOptions::new()
        .write(true)
        .create(true)
        .truncate(false)
        .open(dir.join(LOCK))
}

/// Hands `arrival` to the GitDesk recorded in `dir`. False when none answers, so this launch
/// opens its own window.
pub fn hand_over(dir: &Path, arrival: &Arrival) -> bool {
    // Nobody holds the lock, so whatever GitDesk wrote the record has ended.
    if lock_file(dir).is_ok_and(|lock| lock.try_lock().is_ok()) {
        return false;
    }
    let Ok(record) = std::fs::read_to_string(dir.join(FILE)) else {
        return false;
    };
    let Some((port, token)) = record.trim().split_once(' ') else {
        return false;
    };
    let (Ok(port), Some(message)) = (port.parse::<u16>(), encode(token, arrival)) else {
        return false;
    };
    // The record outlives the GitDesk that wrote it, and its port may since belong to
    // another program, so only the answer shows the launch was taken.
    let Ok(mut stream) =
        TcpStream::connect_timeout(&(Ipv4Addr::LOCALHOST, port).into(), Duration::from_secs(1))
    else {
        return false;
    };
    let _ = stream.set_read_timeout(Some(Duration::from_secs(3)));
    let _ = stream.set_write_timeout(Some(Duration::from_secs(3)));
    // Windows lets only the program in front bring a window forward; this launch is in front.
    #[cfg(windows)]
    unsafe {
        use windows::Win32::UI::WindowsAndMessaging::{ASFW_ANY, AllowSetForegroundWindow};
        let _ = AllowSetForegroundWindow(ASFW_ANY);
    }
    let mut answer = String::new();
    stream.write_all(message.as_bytes()).is_ok()
        && stream.shutdown(Shutdown::Write).is_ok()
        && stream.take(64).read_to_string(&mut answer).is_ok()
        && answer == TAKEN
}

/// Takes later launches from now on and sends each to `sender`, recording where in `dir`.
pub fn listen(dir: &Path, sender: async_channel::Sender<Arrival>) -> std::io::Result<()> {
    let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0))?;
    let token = token();
    std::fs::create_dir_all(dir)?;
    let lock = lock_file(dir)?;
    // Another GitDesk starting at the same moment may hold it; launches still reach this one
    // through the record.
    let _ = lock.try_lock();
    let mut options = std::fs::OpenOptions::new();
    options.write(true).create(true).truncate(true);
    // Other users of the machine must not read the token. On Windows the settings
    // directory is the user's own already.
    #[cfg(unix)]
    std::os::unix::fs::OpenOptionsExt::mode(&mut options, 0o600);
    options
        .open(dir.join(FILE))?
        .write_all(format!("{} {token}\n", listener.local_addr()?.port()).as_bytes())?;
    std::thread::spawn(move || {
        let _held = lock;
        for stream in listener.incoming().flatten() {
            // A launch that never finishes its message must not hold up the next one.
            let _ = stream.set_read_timeout(Some(Duration::from_secs(2)));
            let mut text = String::new();
            if (&stream).take(64 * 1024).read_to_string(&mut text).is_err() {
                continue;
            }
            let Some(arrival) = decode(&token, &text) else {
                continue;
            };
            let _ = (&stream).write_all(TAKEN.as_bytes());
            if sender.send_blocking(arrival).is_err() {
                break;
            }
        }
    });
    Ok(())
}

fn encode(token: &str, arrival: &Arrival) -> Option<String> {
    Some(match arrival {
        Arrival::Link(link) => format!("{token}\nlink\n{link}"),
        Arrival::Folder(path) => format!("{token}\nfolder\n{}", path.to_str()?),
        Arrival::Show => format!("{token}\nshow\n"),
    })
}

fn decode(token: &str, text: &str) -> Option<Arrival> {
    let mut parts = text.splitn(3, '\n');
    if parts.next()? != token {
        return None;
    }
    match (parts.next()?, parts.next().unwrap_or_default()) {
        ("link", link) => Some(Arrival::Link(link.to_owned())),
        ("folder", path) if !path.is_empty() => Some(Arrival::Folder(path.into())),
        ("show", _) => Some(Arrival::Show),
        _ => None,
    }
}

/// 128 random bits as hex.
/// shortcut: std's RandomState, whose keys come from the system's random source, stands in
/// for a random number crate; use one if the token ever guards more than opening a folder.
fn token() -> String {
    use std::hash::{BuildHasher, RandomState};
    let [a, b] = [0u8, 1].map(|n| RandomState::new().hash_one(n));
    format!("{a:016x}{b:016x}")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_launch_is_taken_only_with_the_token() {
        let arrivals = [
            Arrival::Link("x-github-client://openRepo/https://github.com/o/r".into()),
            Arrival::Folder(PathBuf::from("/home/me/a\nb")),
            Arrival::Show,
        ];
        for arrival in arrivals {
            let message = encode("secret", &arrival).unwrap();
            assert_eq!(decode("secret", &message), Some(arrival));
            assert_eq!(decode("other", &message), None);
        }
        assert_eq!(decode("secret", "secret\nfolder\n"), None);
        assert_eq!(decode("secret", "secret\nrun\nrm"), None);
        assert_ne!(token(), token());
        assert_eq!(token().len(), 32);
    }

    #[test]
    fn a_second_launch_reaches_the_first() {
        let dir = std::env::temp_dir().join(format!("gitdesk-instance-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        assert!(!hand_over(&dir, &Arrival::Show), "nothing is running yet");
        let (sender, receiver) = async_channel::unbounded();
        listen(&dir, sender).unwrap();
        let folder = Arrival::Folder(PathBuf::from("C:\\work\\repo"));
        assert!(hand_over(&dir, &folder));
        assert_eq!(receiver.recv_blocking().unwrap(), folder);
        // A record whose port no GitDesk answers on is ignored.
        let stray = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
        let port = stray.local_addr().unwrap().port();
        std::fs::write(dir.join(FILE), format!("{port} token\n")).unwrap();
        std::thread::spawn(move || drop(stray.accept()));
        assert!(!hand_over(&dir, &Arrival::Show));
        let _ = std::fs::remove_dir_all(dir);

        // A record whose GitDesk has ended is passed over without trying its port.
        let ended = std::env::temp_dir().join(format!("gitdesk-ended-{}", std::process::id()));
        std::fs::create_dir_all(&ended).unwrap();
        let port = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
        port.set_nonblocking(true).unwrap();
        let record = format!("{} token\n", port.local_addr().unwrap().port());
        std::fs::write(ended.join(FILE), record).unwrap();
        assert!(!hand_over(&ended, &Arrival::Show));
        assert!(port.accept().is_err(), "the port was tried");
        let _ = std::fs::remove_dir_all(ended);
    }
}
