use super::*;

/// A folder of its own for one test, removed afterwards.
struct Temp(std::path::PathBuf);

impl Temp {
    fn new(name: &str) -> Self {
        let folder = std::env::temp_dir().join(format!("undofold-save-{name}-{}", std::process::id()));
        fs::create_dir(&folder).unwrap();
        Self(folder)
    }
}

impl Drop for Temp {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn pieces(last: Option<&'static str>) -> impl Iterator<Item = Result<Vec<u8>, &'static str>> {
    [Ok(b"one ".to_vec()), Ok(b"two".to_vec())].into_iter().chain(last.map(Err))
}

#[test]
fn only_a_whole_file_stays() {
    let temp = Temp::new("whole");
    let to = temp.0.join("setup.exe");
    save(pieces(None), 7, &to, &mut |_| ()).unwrap();
    assert_eq!(fs::read(&to).unwrap(), b"one two");
    for (bytes, last, code) in [(8, None, "cut_off"), (6, None, "too_big"), (7, Some("stopped"), "stopped")] {
        assert_eq!(save(pieces(last), bytes, &to, &mut |_| ()), Err(code));
        assert!(!to.exists());
    }
    assert_eq!(save(pieces(None), 7, &temp.0, &mut |_| ()), Err("access_denied"));
    assert_eq!(save(pieces(None), 7, &temp.0.join(r"gone\a"), &mut |_| ()), Err("not_saved"));
}

/// Takes some bytes, and then Windows has no room any more.
struct FullDisk(usize);

impl Write for FullDisk {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        let taken = bytes.len().min(self.0);
        self.0 -= taken;
        // ERROR_DISK_FULL
        if taken == 0 { Err(io::Error::from_raw_os_error(112)) } else { Ok(taken) }
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

#[test]
fn a_full_disk_is_said() {
    assert_eq!(write(pieces(None), 7, &mut FullDisk(5), &mut |_| ()), Err("disk_full"));
    assert_eq!(write(pieces(None), 7, &mut FullDisk(7), &mut |_| ()), Ok(()));
}
