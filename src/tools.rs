// SPDX-License-Identifier: MIT-0 OR 0BSD
//! Downloads makerom and bannertool into ./tools when they are missing.
//! Versions are pinned and every archive is checked against its SHA-256.
use sha2::{Digest, Sha256};
use std::{fs, io::{Cursor, Read}, path::{Path, PathBuf}};

struct Download { name: &'static str, url: &'static str, sha256: &'static str }

const MAKEROM: &str = "https://github.com/3DSGuy/Project_CTR/releases/download/makerom-v0.18.4/makerom-v0.18.4";
const BANNERTOOL: &str = "https://github.com/carstene1ns/3ds-bannertool/releases/download/1.2.3/bannertool-1.2.3";

#[cfg(windows)]
const LIST: [Download; 2] = [
    Download { name: "makerom", url: "-win_x86_64.zip", sha256: "d743507dc66d4c6f8efcce05ff8f5f47163a60e54e0e0c57fa12ec2f54acdf2f" },
    Download { name: "bannertool", url: "-windows.zip", sha256: "d0f277bd875e2ad411844378155d27afe124780fcccbd81d9a594e886e2dd3c4" },
];
#[cfg(not(windows))]
const LIST: [Download; 2] = [
    Download { name: "makerom", url: "-ubuntu_x86_64.zip", sha256: "dd596854718c195c6e3229286be485b122921715555af8ae5cf8e9a465d9f970" },
    Download { name: "bannertool", url: "-linux.tar.gz", sha256: "748519d200519db18e9fd00c332ac32f5411e41230258291e89953a76c1f7155" },
];

/// Takes the file called `exe` out of a .zip or .tar.gz archive.
fn extract(archive: &[u8], is_zip: bool, exe: &str) -> Result<Vec<u8>, String> {
    let is_wanted = |p: &Path| p.file_name().is_some_and(|n| n == exe);
    let mut out = Vec::new();
    if is_zip {
        let mut z = zip::ZipArchive::new(Cursor::new(archive)).map_err(|e| e.to_string())?;
        for i in 0..z.len() {
            let mut f = z.by_index(i).map_err(|e| e.to_string())?;
            if is_wanted(Path::new(f.name())) {
                f.read_to_end(&mut out).map_err(|e| e.to_string())?;
                return Ok(out);
            }
        }
    } else {
        let mut t = tar::Archive::new(flate2::read::GzDecoder::new(archive));
        for entry in t.entries().map_err(|e| e.to_string())? {
            let mut f = entry.map_err(|e| e.to_string())?;
            if is_wanted(&f.path().map_err(|e| e.to_string())?) {
                f.read_to_end(&mut out).map_err(|e| e.to_string())?;
                return Ok(out);
            }
        }
    }
    Err(format!("{exe} is not in the downloaded archive"))
}

/// Returns the path of the tool in ./tools, downloading it first if needed.
pub fn fetch(name: &str, log: &dyn Fn(String)) -> Result<PathBuf, String> {
    let d = LIST.iter().find(|d| d.name == name).ok_or_else(|| format!("unknown tool {name}"))?;
    let dir = std::env::current_dir().map_err(|e| e.to_string())?.join("tools");
    let exe = format!("{name}{}", std::env::consts::EXE_SUFFIX);
    let path = dir.join(&exe);
    if path.is_file() {
        make_executable(&path)?;
        return Ok(path);
    }
    if std::env::consts::ARCH != "x86_64" {
        return Err(format!("Automatic download of {name} only works on 64-bit PCs. Put it in ./tools yourself."));
    }
    let base = if name == "makerom" { MAKEROM } else { BANNERTOOL };
    let url = format!("{base}{}", d.url);
    log(format!("Downloading {name} (only the first time)..."));
    // Trust the certificates installed on the system.
    let tls = ureq::tls::TlsConfig::builder().root_certs(ureq::tls::RootCerts::PlatformVerifier).build();
    let agent: ureq::Agent = ureq::Agent::config_builder().tls_config(tls).build().into();
    let data = agent.get(url.as_str()).call()
        .and_then(|mut r| r.body_mut().read_to_vec())
        .map_err(|e| format!("Download of {name} failed, check your Internet connection: {e}"))?;
    let hash: String = Sha256::digest(&data).iter().map(|b| format!("{b:02x}")).collect();
    if hash != d.sha256 {
        return Err(format!("The downloaded {name} does not match the expected SHA-256, it was not installed."));
    }
    let program = extract(&data, d.url.ends_with(".zip"), &exe)?;
    fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    fs::write(&path, program).map_err(|e| format!("{}: {e}", path.display()))?;
    make_executable(&path)?;
    log(format!("{name} installed in {}", dir.display()));
    Ok(path)
}

fn make_executable(_path: &Path) -> Result<(), String> {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(_path, fs::Permissions::from_mode(0o755)).map_err(|e| e.to_string())?;
    }
    Ok(())
}
