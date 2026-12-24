//! Real-ESRGAN, the separate program that enlarges pictures without blurring them. It is not part
//! of the setup: the user downloads it with a button, into the folder of this program.

use std::fs;
use std::io::{Cursor, Read};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicBool, Ordering};

use sha2::{Digest, Sha256};

use crate::problem::{At, Problem, Result};

pub const PAGE: &str = "https://github.com/xinntao/Real-ESRGAN/releases/tag/v0.2.5.0";
const URL: &str = "https://github.com/xinntao/Real-ESRGAN/releases/download/v0.2.5.0/realesrgan-ncnn-vulkan-20220424-windows.zip";
/// Of the zip. Nothing is unpacked if it differs.
pub const SIZE: usize = 45_474_481;
const SHA256: &str = "abc02804e17982a3be33675e4d471e91ea374e65b70167abc09e31acb412802d";

const EXE: &str = "realesrgan-ncnn-vulkan.exe";
const MODEL: &str = "realesrgan-x4plus-anime";
/// What is needed of the zip; the rest are examples and other models.
const FILES: [&str; 4] =
    ["vcomp140.dll", "models/realesrgan-x4plus-anime.bin", "models/realesrgan-x4plus-anime.param", EXE];

/// Holds the checksum of the zip that was unpacked. To move to a newer Real-ESRGAN, change URL, SIZE
/// and SHA256: older copies then no longer count as installed and the download is offered again.
const MARK: &str = "version.txt";

/// Next to this program. The environment variable REAL_ESRGAN selects another folder, for scripts
/// and tests.
pub fn folder() -> Result<PathBuf> {
    if let Some(folder) = std::env::var_os("REAL_ESRGAN") {
        return Ok(folder.into());
    }
    Ok(std::env::current_exe()?.with_file_name("Real-ESRGAN"))
}

fn complete(folder: &Path, sha256: &str) -> bool {
    FILES.iter().all(|file| folder.join(file).is_file())
        && fs::read_to_string(folder.join(MARK)).is_ok_and(|mark| mark == sha256)
}

pub fn ready() -> bool {
    folder().is_ok_and(|folder| complete(&folder, SHA256))
}

/// Downloads, checks and unpacks it. `progress` gets the finished part, 0 to 1.
pub async fn install(progress: impl Fn(f64)) -> Result<()> {
    static RUNNING: AtomicBool = AtomicBool::new(false);
    if RUNNING.swap(true, Ordering::SeqCst) {
        return Ok(());
    }
    let done = async {
        let zip = download(URL, SIZE, progress).await.map_err(|e| Problem::new("downloadFailed", e))?;
        unpack(&zip, SHA256, &folder()?)
    }
    .await;
    RUNNING.store(false, Ordering::SeqCst);
    done
}

/// Gets a file whose size is known. `progress` gets the finished part, 0 to 1.
pub(crate) async fn download(
    url: &str,
    size: usize,
    progress: impl Fn(f64),
) -> std::result::Result<Vec<u8>, reqwest::Error> {
    // The same as in the updater. Fails if there already is one, which is fine.
    #[allow(deprecated)]
    let _ = rustls::crypto::ring::default_provider().install_default();
    let client = reqwest::Client::builder()
        .user_agent("wallpaper-scene-editor")
        .read_timeout(std::time::Duration::from_secs(30))
        .build()?;
    let mut answer = client.get(url).send().await?.error_for_status()?;
    let mut data = Vec::with_capacity(size);
    while let Some(part) = answer.chunk().await? {
        data.extend_from_slice(&part);
        if data.len() > size {
            break; // not the expected file, the check will refuse it
        }
        progress(data.len() as f64 / size as f64);
    }
    Ok(data)
}

/// Writes nothing if the zip is not exactly the expected one.
fn unpack(zip: &[u8], sha256: &str, folder: &Path) -> Result<()> {
    let found: String = Sha256::digest(zip).iter().map(|b| format!("{b:02x}")).collect();
    if found != sha256 {
        return Err(Problem::new("downloadWrong", ""));
    }
    let broken = |e: zip::result::ZipError| Problem::new("downloadFailed", e);
    let mut zip = zip::ZipArchive::new(Cursor::new(zip)).map_err(broken)?;
    for file in FILES {
        let mut data = Vec::new();
        zip.by_name(file).map_err(broken)?.read_to_end(&mut data)?;
        let to = folder.join(file);
        let parent = to.parent().unwrap_or(folder);
        fs::create_dir_all(parent).at(parent)?;
        let new = to.with_extension("new");
        fs::write(&new, data).at(&new)?;
        fs::rename(&new, &to).at(&to)?;
    }
    fs::write(folder.join(MARK), sha256).at(folder)
}

/// Enlarges a picture 4x.
pub fn run(from: &Path, to: &Path) -> Result<()> {
    let folder = folder()?;
    let mut command = Command::new(folder.join(EXE));
    command.arg("-i").arg(from).arg("-o").arg(to);
    command.args(["-n", MODEL, "-s", "4", "-m"]).arg(folder.join("models"));
    std::os::windows::process::CommandExt::creation_flags(&mut command, 0x0800_0000); // no console window
    let done = command.output()?;
    if !done.status.success() || !to.exists() {
        let text = String::from_utf8_lossy(&done.stderr);
        let tail: Vec<&str> = text.trim().lines().rev().take(6).collect();
        return Err(Problem::new("esrganFailed", tail.into_iter().rev().collect::<Vec<_>>().join("\n")));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    #[test]
    fn only_the_expected_file_is_unpacked() {
        let mut zip = zip::ZipWriter::new(Cursor::new(Vec::new()));
        for name in FILES.iter().chain(&["input.jpg"]) {
            zip.start_file(*name, zip::write::SimpleFileOptions::default()).unwrap();
            zip.write_all(name.as_bytes()).unwrap();
        }
        let mut zip = zip.finish().unwrap().into_inner();
        let sum: String = Sha256::digest(&zip).iter().map(|b| format!("{b:02x}")).collect();
        let dir = tempfile::tempdir().unwrap();
        let folder = dir.path().join("Real-ESRGAN");

        unpack(&zip, &sum, &folder).unwrap();
        assert!(complete(&folder, &sum) && !folder.join("input.jpg").exists());
        assert_eq!(fs::read_to_string(folder.join(EXE)).unwrap(), EXE);
        assert!(!complete(&folder, "a newer version"));

        fs::remove_dir_all(&folder).unwrap();
        zip[40] ^= 1;
        assert_eq!(unpack(&zip, &sum, &folder).unwrap_err().code, "downloadWrong");
        assert!(!folder.exists());
    }
}
