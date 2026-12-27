//! Indra OCR's model files: what they are, whether they are here, and fetching
//! them when the user asks. They are never bundled with Pagemelt.
//!
//! Every file comes from a pinned Hugging Face revision and is kept only when
//! its size and SHA-256 match.

use std::fs::File;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::time::Duration;

use sha2::{Digest, Sha256};

const HOST: &str = "https://huggingface.co";

/// What a conversion says when the models were never downloaded.
pub const NOT_DOWNLOADED: &str =
    "Indra's models are not downloaded. Open Settings, Advanced, and download them.";

/// Which model set.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Variant {
    /// Multilingual and handwriting; modified OpenRAIL-M weights.
    Default,
    /// Printed Latin script only; Apache-2.0 weights.
    Tiny,
}

/// One pinned file.
#[derive(Debug, Clone, Copy)]
pub struct ModelFile {
    pub name: &'static str,
    pub bytes: u64,
    pub sha256: &'static str,
}

const fn file(name: &'static str, bytes: u64, sha256: &'static str) -> ModelFile {
    ModelFile {
        name,
        bytes,
        sha256,
    }
}

/// `datalab-to/indra-ocr` tag v1.2.0, without the math models.
#[rustfmt::skip]
const DEFAULT_FILES: &[ModelFile] = &[
    file("LICENSE", 14_744, "b6be9042dce439368b606444256cd97624a97c67dfae33957b87c3a0b461ae03"),
    file("det.onnx", 389_948, "f2bd4cba23e9c328cf7ec824634e423e191a2c6aacbbf35c62bd79dd70f62f59"),
    file("hw.onnx", 191_005, "a93343c37e5566669252b718145bc6419b359a3bc44c4e22121a12a6d76fec4a"),
    file("lm.npz", 15_375_436, "c5846a4fd7b56419a75d9555a8372fcacf922e88b7b5bf514658f16614f8b6de"),
    file("lm_cjk.npz", 18_955_160, "6d64f13f4f90f4e529bd63340c6df76238d007feaef2abb903d8cd28d92bc2f3"),
    file("lm_world.npz", 11_641_215, "34df5e74a2fcbb9cf5e7f360a559375ffa2e04d2d2943a42308c177bcb444d5d"),
    file("meta.json", 212_035, "8c28c6f0aeb81fa23b39ba4e5a89279a19755719fde5b948e0c8dacd71700115"),
    file("order.onnx", 3_025_760, "39e88629bca761896834379e33e65ffbf5a4b92bb937d60a73797cf8d23a7fc0"),
    file("orient.onnx", 371_802, "20eaf670f55a7cf9facfe1bdd6c7b8e40be75bbf4d48a3df43f66aa3bbd874fd"),
    file("rec.onnx", 5_040_846, "f70335cbbe4162130a414d6c360857f05b6380d4f9af5d8980685508be7bb0f7"),
    file("rec_cjk.onnx", 10_174_686, "e4703a817d413713089a078acbb2ba022dc20e6d688abfa1e2ff3a3bcb904f61"),
    file("rec_hw.onnx", 5_073_807, "727feec5fa3f0258e74194e55a6904b9d588a0943e79496b09db24602c9c489b"),
    file("rec_rtl.onnx", 4_811_378, "4e03410c5c8bc403597073b6f33c5f8e3bdcaa51094702ec36e6dfd7b599d267"),
    file("rec_world.onnx", 5_626_675, "050392e23392bee3bd40509689319f204372947d145d10ce4dd3026cf091d544"),
    file("script.onnx", 191_630, "b6ce4e926e19c243faaf37bd46880398bf2cb4ae56a29e1177a3b017c1280e36"),
    file("table_verify.json", 6_407, "3aa1e21044109c17d46842f8306b68c4919e506840fa3a76ba071ca2c850edd9"),
    file("tsr_refine.onnx", 472_688, "742c4f35c44935f723e24ec0d41361b0ac7d8de72372c0812a9730356db34f8e"),
    file("tsr_rel.onnx", 5_632_014, "013cc764c34978cf762c59e1c774f643112b8afd7a3409a1ae840da0ff8f59fc"),
    file("tsr_split.onnx", 1_521_197, "1df1e71a0da41251d3da15f1e61b9426ab9b83454674e8a5f43ac1461d309454"),
];

/// `datalab-to/indra-tiny` tag v1.
#[rustfmt::skip]
const TINY_FILES: &[ModelFile] = &[
    file("LICENSE", 11_358, "cfc7749b96f63bd31c3c42b5c471bf756814053e847c10f3eb003417bc523d30"),
    file("det.onnx", 114_083, "3b7af3238a3fdc7edb042a169b977bcc9fa24675ba89d580e0603c4ba4132c82"),
    file("meta.json", 20_799, "269982c8d877324427ab90c2a99b3d07995a168e8f3873e5ef8cedcb6886e3bd"),
    file("order.onnx", 279_738, "bed19d0e6d1fdc4b536d920765efdcd68362c9a81033c1e793b39720d88b064c"),
    file("orient.onnx", 60_475, "1d3b50d64ac37774475db48511ae2c0e8819e0728df3af43bde4dd5138773592"),
    file("rec.onnx", 298_242, "b8606c991c411b4f7c95dbe0b87d4de952bcb1fe418190ddfbc53a5080d17019"),
    file("table_verify.json", 6_407, "3aa1e21044109c17d46842f8306b68c4919e506840fa3a76ba071ca2c850edd9"),
    file("tsr_rel.onnx", 143_693, "587225948bd8dd39be9cdb41d932084dd35a33f16258cba2cc2609059899a0a1"),
    file("tsr_split.onnx", 78_808, "644528ba4c613967dad4ad2b3d7c71e59b7a193b7f785b23858d14bff9425371"),
];

impl Variant {
    /// The Hugging Face repository.
    pub fn repository(self) -> &'static str {
        match self {
            Self::Default => "datalab-to/indra-ocr",
            Self::Tiny => "datalab-to/indra-tiny",
        }
    }

    /// The pinned commit of that repository.
    pub fn revision(self) -> &'static str {
        match self {
            Self::Default => "b49cce01a91d933d64b99554725185ae77b0a3ed",
            Self::Tiny => "2b41efa372d795ef8e30eb1e44d3e23600dce3bf",
        }
    }

    pub fn files(self) -> &'static [ModelFile] {
        match self {
            Self::Default => DEFAULT_FILES,
            Self::Tiny => TINY_FILES,
        }
    }

    /// Bytes the whole set takes to download.
    pub fn bytes(self) -> u64 {
        self.files().iter().map(|f| f.bytes).sum()
    }

    /// Where this set lives under the models folder. A new revision gets a new folder.
    pub fn dir(self, root: &Path) -> PathBuf {
        let repository = self.repository();
        let name = repository.rsplit('/').next().unwrap_or(repository);
        root.join(format!("{name}-{}", &self.revision()[..8]))
    }
}

/// Whether every file of the set is in `dir`. Hashes were checked on the way in.
pub fn installed(dir: &Path, variant: Variant) -> bool {
    variant.files().iter().all(|f| is_present(dir, f))
}

fn is_present(dir: &Path, f: &ModelFile) -> bool {
    std::fs::metadata(dir.join(f.name)).is_ok_and(|m| m.is_file() && m.len() == f.bytes)
}

#[derive(Debug, thiserror::Error)]
pub enum DownloadError {
    #[error(
        "could not download {file} from Hugging Face. Check the internet connection ({reason})"
    )]
    Network { file: &'static str, reason: String },
    #[error("the downloaded {0} does not match the expected file, so it was discarded")]
    Mismatch(&'static str),
    #[error("could not save the models: {0}")]
    Disk(#[from] std::io::Error),
}

/// Downloads the set's missing files into `dir`, reporting `(bytes done, total)`.
/// Call only when the user asked: this is the one place Pagemelt uses the network
/// on its own behalf.
///
/// # Errors
/// [`DownloadError`]; finished files are kept, so a retry resumes after them.
pub fn download(
    dir: &Path,
    variant: Variant,
    progress: &mut dyn FnMut(u64, u64),
) -> Result<(), DownloadError> {
    let base = format!(
        "{HOST}/{}/resolve/{}",
        variant.repository(),
        variant.revision()
    );
    fetch(&base, variant.files(), dir, progress)
}

fn fetch(
    base: &str,
    files: &[ModelFile],
    dir: &Path,
    progress: &mut dyn FnMut(u64, u64),
) -> Result<(), DownloadError> {
    let total = files.iter().map(|f| f.bytes).sum();
    std::fs::create_dir_all(dir)?;
    let agent: ureq::Agent = ureq::Agent::config_builder()
        .timeout_connect(Some(Duration::from_secs(30)))
        .timeout_recv_response(Some(Duration::from_secs(60)))
        .timeout_recv_body(Some(Duration::from_secs(1_800)))
        .build()
        .into();
    let mut done = 0;
    progress(done, total);
    for f in files {
        if is_present(dir, f) {
            done += f.bytes;
            progress(done, total);
            continue;
        }
        let failed = |e: &dyn std::fmt::Display| DownloadError::Network {
            file: f.name,
            reason: e.to_string(),
        };
        let mut response = agent
            .get(format!("{base}/{}", f.name))
            .call()
            .map_err(|e| failed(&e))?;
        let part = dir.join(format!("{}.part", f.name));
        let mut out = File::create(&part)?;
        let mut hash = Sha256::new();
        // One byte over the expected size is enough to know it is wrong.
        let mut body = response.body_mut().as_reader().take(f.bytes + 1);
        let mut buffer = vec![0; 64 * 1024];
        let mut length = 0;
        loop {
            let n = body.read(&mut buffer).map_err(|e| failed(&e))?;
            if n == 0 {
                break;
            }
            hash.update(&buffer[..n]);
            out.write_all(&buffer[..n])?;
            length += n as u64;
            progress(done + length.min(f.bytes), total);
        }
        out.sync_all()?;
        let digest: String = hash.finalize().iter().map(|b| format!("{b:02x}")).collect();
        if length != f.bytes || digest != f.sha256 {
            std::fs::remove_file(&part)?;
            return Err(DownloadError::Mismatch(f.name));
        }
        std::fs::rename(&part, dir.join(f.name))?;
        done += f.bytes;
        progress(done, total);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use std::io::{BufRead, BufReader};
    use std::net::TcpListener;

    use super::*;

    const HELLO: ModelFile = file(
        "a.onnx",
        5,
        "2cf24dba5fb0a30e26e83b2ac5b9e29e1b161e5c1fa7425e73043362938b9824",
    );

    /// Serves `body` to one request.
    fn serve(body: &'static str) -> String {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://{}", listener.local_addr().unwrap());
        std::thread::spawn(move || {
            let (stream, _) = listener.accept().unwrap();
            let mut reader = BufReader::new(stream);
            let mut line = String::new();
            while reader.read_line(&mut line).unwrap() > 2 {
                line.clear();
            }
            write!(
                reader.get_mut(),
                "HTTP/1.1 200 OK\r\nConnection: close\r\nContent-Length: {}\r\n\r\n{body}",
                body.len()
            )
            .unwrap();
        });
        url
    }

    fn temp(name: &str) -> PathBuf {
        let dir =
            std::env::temp_dir().join(format!("pagemelt-indra-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        dir
    }

    #[test]
    fn a_matching_file_is_kept_and_not_fetched_again() {
        let dir = temp("ok");
        let mut seen = Vec::new();
        fetch(&serve("hello"), &[HELLO], &dir, &mut |d, t| {
            seen.push((d, t))
        })
        .unwrap();
        assert_eq!(std::fs::read(dir.join("a.onnx")).unwrap(), b"hello");
        assert_eq!(seen.last(), Some(&(5, 5)));
        // No server: a second run must not need one.
        fetch("http://127.0.0.1:1", &[HELLO], &dir, &mut |_, _| {}).unwrap();
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn a_wrong_file_is_discarded() {
        for body in ["jello", "hello!", "he"] {
            let dir = temp(body);
            let e = fetch(&serve(body), &[HELLO], &dir, &mut |_, _| {}).unwrap_err();
            assert!(matches!(e, DownloadError::Mismatch("a.onnx")), "{e}");
            assert_eq!(std::fs::read_dir(&dir).unwrap().count(), 0);
            std::fs::remove_dir_all(dir).unwrap();
        }
    }

    #[test]
    fn being_offline_is_a_clear_error() {
        let dir = temp("offline");
        let e = fetch("http://127.0.0.1:1", &[HELLO], &dir, &mut |_, _| {}).unwrap_err();
        assert!(
            e.to_string().contains("Check the internet connection"),
            "{e}"
        );
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn each_variant_has_its_own_folder() {
        let root = Path::new("m");
        assert_eq!(
            Variant::Default.dir(root),
            Path::new("m/indra-ocr-b49cce01")
        );
        assert_eq!(Variant::Tiny.dir(root), Path::new("m/indra-tiny-2b41efa3"));
        assert!(!installed(root, Variant::Tiny));
    }
}
