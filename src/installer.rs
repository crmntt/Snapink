//! Keep the running image until the verified replacement launches successfully.
use sha2::{Digest, Sha256};
use std::{
    fs::{self, File, OpenOptions},
    io::{self, Write},
    os::windows::ffi::OsStrExt,
    os::windows::fs::OpenOptionsExt,
    path::{Path, PathBuf},
    process::{self, Command},
};
use windows_sys::Win32::{
    Foundation::{CloseHandle, WAIT_OBJECT_0},
    Storage::FileSystem::{MoveFileW, FILE_SHARE_READ},
    System::Threading::{OpenProcess, WaitForSingleObject, PROCESS_SYNCHRONIZE},
};

const RESTART: &str = "--snapink-restart=";
const FOLDER: &str = "Can’t replace Snapink here. Move the EXE to a writable folder and retry.";
const RESTORE: &str = "Couldn’t restore Snapink. Recover the .old file beside the EXE.";
const LAUNCH: &str = "Couldn’t launch the update. The previous version was restored.";

// Move within the same directory, never overwriting an unrelated file.
fn move_file(from: &Path, to: &Path) -> io::Result<()> {
    let wide = |p: &Path| p.as_os_str().encode_wide().chain([0]).collect::<Vec<_>>();
    if unsafe { MoveFileW(wide(from).as_ptr(), wide(to).as_ptr()) } == 0 {
        return Err(io::Error::last_os_error());
    }
    Ok(())
}

fn backup(exe: &Path, pid: u32, digest: &str) -> PathBuf {
    exe.with_file_name(format!(".snapink-{pid}-{digest}.old"))
}

fn checksum(path: &Path) -> io::Result<String> {
    let mut hash = Sha256::new();
    io::copy(&mut File::open(path)?, &mut hash)?;
    Ok(format!("{:x}", hash.finalize()))
}

pub fn restart(bytes: &[u8], tray: bool) -> Result<(), &'static str> {
    let exe = std::env::current_exe().map_err(|_| FOLDER)?;
    replace(&exe, bytes, |arg| {
        let mut command = Command::new(&exe);
        command.arg(arg);
        if tray {
            command.arg("--tray");
        }
        command.spawn().map(|_| ())
    })
}

fn replace(
    exe: &Path,
    bytes: &[u8],
    launch: impl FnOnce(&str) -> io::Result<()>,
) -> Result<(), &'static str> {
    let pid = process::id();
    let digest = checksum(exe).map_err(|_| FOLDER)?;
    let old = backup(exe, pid, &digest);
    let stage = exe.with_file_name(format!(".snapink-{pid}.tmp"));
    let mut file = File::create_new(&stage).map_err(|_| FOLDER)?;
    let written = file.write_all(bytes).and_then(|_| file.sync_all());
    drop(file);
    if written.is_err() || move_file(exe, &old).is_err() {
        let _ = fs::remove_file(stage);
        return Err(FOLDER);
    }
    if move_file(&stage, exe).is_err() {
        let _ = fs::remove_file(stage);
        move_file(&old, exe).map_err(|_| RESTORE)?;
        return Err(FOLDER);
    }

    // Lock against writes and renames while checking the installed bytes and
    // starting the process. Never execute a partial or substituted download.
    let result = (|| {
        let mut image = OpenOptions::new()
            .read(true)
            .share_mode(FILE_SHARE_READ)
            .open(exe)?;
        let mut hash = Sha256::new();
        io::copy(&mut image, &mut hash)?;
        if hash.finalize() != Sha256::digest(bytes) {
            return Err(io::Error::other("Installed file changed"));
        }
        launch(&format!("{RESTART}{pid}:{digest}"))
    })();
    if result.is_err() {
        fs::rename(&old, exe).map_err(|_| RESTORE)?;
        return Err(LAUNCH);
    }
    Ok(())
}

// Run before the single-instance check. The old process still owns the tray
// icon, window and shortcut registrations until it finishes shutting down.
pub fn finish_restart() -> bool {
    let Some(arg) =
        std::env::args_os().find_map(|s| s.to_str()?.strip_prefix(RESTART).map(String::from))
    else {
        return false;
    };
    finish_from(&arg)
}

fn finish_from(arg: &str) -> bool {
    let Some((pid, digest)) = arg.split_once(':') else {
        return false;
    };
    let (Ok(pid), Ok(exe)) = (pid.parse::<u32>(), std::env::current_exe()) else {
        return false;
    };
    if pid == process::id() || digest.len() != 64 || !digest.bytes().all(|b| b.is_ascii_hexdigit())
    {
        return false;
    }
    let old = backup(&exe, pid, digest);
    if !old.is_file() {
        return false;
    }
    unsafe {
        let parent = OpenProcess(PROCESS_SYNCHRONIZE, 0, pid);
        if !parent.is_null() {
            let done = WaitForSingleObject(parent, 15000);
            CloseHandle(parent);
            if done != WAIT_OBJECT_0 {
                return false;
            }
        }
    }
    // Only remove our own, unchanged backup. No path comes from the command line.
    if checksum(&old).is_ok_and(|actual| actual == digest) {
        let _ = fs::remove_file(old);
    }
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fixture(name: &str) -> PathBuf {
        let path = PathBuf::from("target").join(format!(
            "{name} {} {}",
            process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        fs::create_dir(&path).unwrap();
        path.canonicalize().unwrap()
    }

    #[test]
    fn launch_failure_restores_original_and_respects_collisions() {
        let dir = fixture("rollback");
        let exe = dir.join("custom.exe");
        fs::write(&exe, b"original").unwrap();
        let old = backup(&exe, process::id(), &checksum(&exe).unwrap());
        fs::write(&old, b"unrelated").unwrap();
        assert_eq!(replace(&exe, b"replacement", |_| panic!()), Err(FOLDER));
        assert_eq!(fs::read(&old).unwrap(), b"unrelated");
        fs::remove_file(old).unwrap();
        assert_eq!(
            replace(&exe, b"replacement", |_| {
                assert_eq!(fs::read(&exe).unwrap(), b"replacement");
                Err(io::Error::other("simulated launch failure"))
            }),
            Err(LAUNCH)
        );
        assert_eq!(fs::read(&exe).unwrap(), b"original");
        fs::remove_file(exe).unwrap();
        fs::remove_dir(dir).unwrap();
    }

    // Both stages run only inside a disposable copy of this test executable.
    #[test]
    #[ignore = "Called by running_image_restart"]
    fn restart_stage() {
        let exe = std::env::current_exe().unwrap();
        if exe.file_name().unwrap() != "Snapink test.exe" {
            return;
        }
        if let Ok(arg) = std::env::var("SNAPINK_TEST_HANDOFF") {
            assert!(finish_from(arg.strip_prefix(RESTART).unwrap()));
            fs::write(exe.with_extension("ok"), b"restarted").unwrap();
        } else {
            let mut image = fs::read(&exe).unwrap();
            image.extend_from_slice(b"test update");
            replace(&exe, &image, |arg| {
                stage_command(&exe)
                    .env("SNAPINK_TEST_HANDOFF", arg)
                    .spawn()
                    .map(|_| ())
            })
            .unwrap();
            std::thread::sleep(std::time::Duration::from_millis(150));
        }
    }

    fn stage_command(exe: &Path) -> Command {
        let mut cmd = Command::new(exe);
        cmd.args(["--ignored", "--exact", "installer::tests::restart_stage"]);
        cmd
    }

    #[test]
    fn running_image_restart() {
        let dir = fixture("update test");
        let exe = dir.join("Snapink test.exe");
        fs::copy(std::env::current_exe().unwrap(), &exe).unwrap();
        let result = stage_command(&exe)
            .env_remove("SNAPINK_TEST_HANDOFF")
            .output()
            .unwrap();
        assert!(
            result.status.success(),
            "{}",
            String::from_utf8_lossy(&result.stdout)
        );
        let marker = exe.with_extension("ok");
        for _ in 0..100 {
            if marker.exists() {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(50));
        }
        assert!(
            marker.exists(),
            "{}",
            String::from_utf8_lossy(&result.stdout)
        );
        assert!(fs::read(&exe).unwrap().ends_with(b"test update"));
        fs::remove_file(marker).unwrap();
        fs::remove_file(exe).unwrap();
        fs::remove_dir(dir).unwrap();
    }
}
