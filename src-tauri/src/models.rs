//! The three small neural networks that find where a character moves, see `find.rs`. They are not part
//! of the setup: the user downloads them with a button, into the folder of this program. They run on
//! this computer, no picture is sent anywhere.

use std::fs;
use std::io::{Cursor, Read};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};

use rten::Model;
use sha2::{Digest, Sha256};

use crate::enlarger::download;
use crate::problem::{At, Problem, Result};

struct Source {
    file: &'static str,
    url: &'static str,
    size: usize,
    sha256: &'static str,
    /// Where it is in the zip, if it is one.
    inside: Option<&'static str>,
}

/// To move to newer ones, change these lines: older copies then no longer count as installed.
const SOURCES: [Source; 3] = [
    // MIT, https://huggingface.co/deepghs/anime_face_detection
    Source {
        file: "face.onnx",
        url: "https://huggingface.co/deepghs/anime_face_detection/resolve/main/face_detect_v1.4_n/model.onnx",
        size: 12_102_558,
        sha256: "fd860b650a4377046842c3cd80d01b0b408bdfbdb4acee5759630f82c6ef04a9",
        inside: None,
    },
    // MIT, https://github.com/hysts/anime-face-detector, converted by https://github.com/axinc-ai/ailia-models
    Source {
        file: "eyes.onnx",
        url: "https://storage.googleapis.com/ailia-models/anime-face-detector/anime-face_hrnetv2.onnx",
        size: 38_601_913,
        sha256: "bfee98eefbff86838e58b753849766498e77a0abf47cb6a6619620e2ed4137fb",
        inside: None,
    },
    // Apache 2.0, https://github.com/open-mmlab/mmpose/tree/main/projects/rtmpose
    Source {
        file: "body.onnx",
        url: "https://download.openmmlab.com/mmpose/v1/projects/rtmposev1/onnx_sdk/rtmpose-m_simcc-body7_pt-body7-halpe26_700e-256x192-4d3e73dd_20230605.zip",
        size: 52_089_522,
        sha256: "55b81170e236040b59fc792ad0a8315301ac4c079a3bdb1095d838aad3088d18",
        inside: Some("20230831/rtmpose_onnx/rtmpose-m_simcc-body7_pt-body7-halpe26_700e-256x192-4d3e73dd_20230605/end2end.onnx"),
    },
];
/// Holds the checksums of what was installed.
const MARK: &str = "version.txt";

/// Of all downloads together.
pub fn size() -> usize {
    SOURCES.iter().map(|s| s.size).sum()
}
/// Where they come from.
pub fn pages() -> [&'static str; 3] {
    [
        "https://huggingface.co/deepghs/anime_face_detection",
        "https://github.com/hysts/anime-face-detector",
        "https://github.com/open-mmlab/mmpose",
    ]
}

/// Next to this program. The environment variable MOTION_MODELS selects another folder, for scripts
/// and tests.
pub fn folder() -> Result<PathBuf> {
    if let Some(folder) = std::env::var_os("MOTION_MODELS") {
        return Ok(folder.into());
    }
    Ok(std::env::current_exe()?.with_file_name("Motion Models"))
}

fn mark(sources: &[Source]) -> String {
    sources.iter().map(|s| s.sha256).collect::<Vec<_>>().join("\n")
}

fn complete(folder: &Path, sources: &[Source]) -> bool {
    sources.iter().all(|s| folder.join(s.file).is_file())
        && fs::read_to_string(folder.join(MARK)).is_ok_and(|found| found == mark(sources))
}

pub fn ready() -> bool {
    folder().is_ok_and(|folder| complete(&folder, &SOURCES))
}

/// Downloads and checks them. `progress` gets the finished part, 0 to 1.
pub async fn install(progress: impl Fn(f64)) -> Result<()> {
    static RUNNING: AtomicBool = AtomicBool::new(false);
    if RUNNING.swap(true, Ordering::SeqCst) {
        return Ok(());
    }
    let done = async {
        let folder = folder()?;
        let mut before = 0;
        for source in &SOURCES {
            let part = |n: f64| progress((before as f64 + n * source.size as f64) / size() as f64);
            let data = download(source.url, source.size, part).await.map_err(|e| Problem::new("downloadFailed", e))?;
            put(source, data, &folder)?;
            before += source.size;
        }
        fs::write(folder.join(MARK), mark(&SOURCES)).at(&folder)
    }
    .await;
    RUNNING.store(false, Ordering::SeqCst);
    done
}

/// Writes nothing if the file is not exactly the expected one.
fn put(source: &Source, data: Vec<u8>, folder: &Path) -> Result<()> {
    let found: String = Sha256::digest(&data).iter().map(|b| format!("{b:02x}")).collect();
    if found != source.sha256 {
        return Err(Problem::new("downloadWrong", ""));
    }
    let broken = |e: zip::result::ZipError| Problem::new("downloadFailed", e);
    let data = match source.inside {
        None => data,
        Some(name) => {
            let mut zip = zip::ZipArchive::new(Cursor::new(data)).map_err(broken)?;
            let mut file = Vec::new();
            zip.by_name(name).map_err(broken)?.read_to_end(&mut file)?;
            file
        }
    };
    fs::create_dir_all(folder).at(folder)?;
    let to = folder.join(source.file);
    let new = to.with_extension("new");
    fs::write(&new, data).at(&new)?;
    fs::rename(&new, &to).at(&to)
}

pub struct Models {
    pub face: Model,
    pub eyes: Model,
    pub body: Model,
}

impl Models {
    pub fn load() -> Result<Self> {
        if !ready() {
            return Err(Problem::new("finderMissing", ""));
        }
        let folder = folder()?;
        let load = |file: &str| Model::load_file(folder.join(file)).map_err(|e| Problem::new("finderFailed", e));
        Ok(Self { face: load("face.onnx")?, eyes: load("eyes.onnx")?, body: load("body.onnx")? })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_expected_files_are_installed() {
        let dir = tempfile::tempdir().unwrap();
        let folder = dir.path().join("Motion Models");
        let sum = |data: &[u8]| -> &'static str {
            Sha256::digest(data).iter().map(|b| format!("{b:02x}")).collect::<String>().leak()
        };
        let mut zip = zip::ZipWriter::new(Cursor::new(Vec::new()));
        zip.start_file("a/b.onnx", zip::write::SimpleFileOptions::default()).unwrap();
        std::io::Write::write_all(&mut zip, b"inside").unwrap();
        let zip = zip.finish().unwrap().into_inner();
        let plain = Source { file: "one.onnx", url: "", size: 0, sha256: sum(b"plain"), inside: None };
        let packed = Source { file: "two.onnx", url: "", size: 0, sha256: sum(&zip), inside: Some("a/b.onnx") };

        assert!(put(&plain, b"something else".to_vec(), &folder).is_err() && !folder.exists());
        put(&plain, b"plain".to_vec(), &folder).unwrap();
        put(&packed, zip, &folder).unwrap();
        assert_eq!(fs::read(folder.join("two.onnx")).unwrap(), b"inside");
        let both = [plain, packed];
        assert!(!complete(&folder, &both));
        fs::write(folder.join(MARK), mark(&both)).unwrap();
        assert!(complete(&folder, &both));
        assert!(!complete(&folder, &both[..1]));
    }
}
