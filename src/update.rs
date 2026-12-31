//! GitHubのリリースからアプリ自体を更新する

use std::{
    io::{Cursor, Read},
    path::{Path, PathBuf},
    process::{Command, Stdio},
};

use anyhow::{Context as _, Result, bail};
use ring::signature::{ED25519, UnparsedPublicKey};

use crate::{
    net,
    tools::{find_hash, get, sha256},
};

pub const RELEASES: &str = "https://github.com/minittupoyo/aburio/releases";

/// `SHA256SUMS.sig`を検証する公開鍵。秘密鍵はActionsのシークレットに置く
const PUBLIC_KEY: [u8; 32] = [
    0xdc, 0xe2, 0xf4, 0xc0, 0xb0, 0x54, 0x3a, 0x1e, 0x8f, 0x5b, 0x93, 0xe7, 0x2a, 0x10, 0x40, 0x6f,
    0xca, 0x20, 0x36, 0x01, 0x41, 0x77, 0x50, 0xae, 0x46, 0x4c, 0x77, 0x2b, 0x31, 0xa7, 0xcf, 0x2b,
];

/// 導入方法。更新の当て方が変わる
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Install {
    /// NSISのインストーラー
    WindowsSetup,
    /// zipやtar.gzから展開した実行ファイル
    Portable,
    /// pkgで入れた.app
    MacPkg,
    /// 自分では置き換えられないので通知だけする
    Manual,
    /// パッケージマネージャーが更新する
    Managed,
}

#[derive(Clone)]
pub struct Release {
    pub version: String,
    /// 署名を検証済みの`SHA256SUMS`
    sums: String,
}

/// 更新を当てた後にすること
pub enum Applied {
    Restart(PathBuf),
    Quit,
}

pub fn install_kind() -> Install {
    static KIND: std::sync::OnceLock<Install> = std::sync::OnceLock::new();
    *KIND.get_or_init(|| {
        let Ok(exe) = std::env::current_exe() else {
            return Install::Manual;
        };
        if cfg!(windows) {
            if exe.with_file_name("uninstall.exe").exists() {
                Install::WindowsSetup
            } else {
                portable(&exe)
            }
        } else if cfg!(target_os = "macos") {
            if exe.starts_with("/Applications/aburio.app") {
                Install::MacPkg
            } else {
                Install::Manual
            }
        } else if exe.starts_with("/usr") && !exe.starts_with("/usr/local") {
            if Path::new("/var/lib/pacman/local").is_dir() {
                Install::Managed
            } else {
                Install::Manual
            }
        } else {
            portable(&exe)
        }
    })
}

/// 同じフォルダに書き込めなければ置き換えられない
fn portable(exe: &Path) -> Install {
    let probe = exe.with_extension("probe");
    if std::fs::File::create_new(&probe).is_err() {
        return Install::Manual;
    }
    let _ = std::fs::remove_file(probe);
    Install::Portable
}

/// 前回の更新で残ったファイルを消す
pub fn clean_up() {
    let _ = std::fs::remove_dir_all(download_dir());
    if cfg!(windows)
        && let Ok(exe) = std::env::current_exe()
    {
        let _ = std::fs::remove_file(exe.with_extension("old"));
    }
}

fn download_dir() -> PathBuf {
    dirs::data_dir().unwrap_or_default().join("aburio/update")
}

fn parse_version(version: &str) -> Option<[u32; 3]> {
    let mut parts = version.split('.').map(|p| p.parse().ok());
    let parsed = [parts.next()??, parts.next()??, parts.next()??];
    parts.next().is_none().then_some(parsed)
}

fn release_version(sums: &str) -> Option<&str> {
    sums.split_whitespace().find_map(|word| {
        word.trim_start_matches('*')
            .strip_prefix("aburio-")?
            .strip_suffix("-linux-x86_64.tar.gz")
    })
}

fn verify(public_key: &[u8], sums: &[u8], signature: &[u8]) -> Result<()> {
    UnparsedPublicKey::new(&ED25519, public_key)
        .verify(sums, signature)
        .map_err(|_| anyhow::anyhow!("署名が一致しません"))
}

async fn fetch_latest() -> Result<Option<Release>> {
    let base = format!("{RELEASES}/latest/download");
    let sums = get(&format!("{base}/SHA256SUMS")).await?;
    let signature = get(&format!("{base}/SHA256SUMS.sig"))
        .await
        .context("署名がありません")?;
    verify(&PUBLIC_KEY, &sums, &signature)?;
    let sums = String::from_utf8(sums)?;
    let version = release_version(&sums)
        .context("バージョンが分かりません")?
        .to_string();
    let latest = parse_version(&version).context("バージョンが不正です")?;
    let current = parse_version(env!("CARGO_PKG_VERSION")).context("バージョンが不正です")?;
    Ok((latest > current).then_some(Release { version, sums }))
}

/// 現在より新しいリリースがあれば返す
pub async fn check() -> Result<Option<Release>> {
    net::run(fetch_latest()).await
}

fn asset_name(kind: Install, version: &str) -> Result<String> {
    use std::env::consts::{ARCH, OS};
    Ok(match (kind, OS) {
        (Install::WindowsSetup, _) => format!("aburio-{version}-windows-{ARCH}-setup.exe"),
        (Install::Portable, "windows") => format!("aburio-{version}-windows-{ARCH}.zip"),
        (Install::Portable, "linux") => format!("aburio-{version}-linux-{ARCH}.tar.gz"),
        (Install::MacPkg, _) => format!("aburio-{version}-macos-{ARCH}.pkg"),
        _ => bail!("この環境は自動で更新できません"),
    })
}

async fn download(release: &Release, name: &str) -> Result<Vec<u8>> {
    let expected = find_hash(&release.sums, name).context("この環境向けのファイルがありません")?;
    let url = format!("{RELEASES}/download/v{}/{name}", release.version);
    let bytes = get(&url).await?;
    if sha256(&bytes) != expected {
        bail!("{name}のチェックサムが一致しません");
    }
    Ok(bytes)
}

fn extract_zip(archive: Vec<u8>, member: &str) -> Result<Vec<u8>> {
    let mut archive = zip::ZipArchive::new(Cursor::new(archive))?;
    let mut bytes = Vec::new();
    archive.by_name(member)?.read_to_end(&mut bytes)?;
    Ok(bytes)
}

fn extract_tar(archive: &Path, member: &str) -> Result<Vec<u8>> {
    let output = Command::new("tar")
        .arg("-xzOf")
        .arg(archive)
        .arg(member)
        .stderr(Stdio::inherit())
        .output()?;
    if !output.status.success() || output.stdout.is_empty() {
        bail!("展開できません");
    }
    Ok(output.stdout)
}

/// 実行中のファイルは上書きできないため、別名で書いてから入れ替える
fn replace(exe: &Path, bytes: &[u8]) -> Result<()> {
    let new = exe.with_extension("new");
    std::fs::write(&new, bytes)?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&new, std::fs::Permissions::from_mode(0o755))?;
    }
    if cfg!(windows) {
        // Windowsは実行中のファイルの改名だけができる
        let old = exe.with_extension("old");
        let _ = std::fs::remove_file(&old);
        std::fs::rename(exe, &old)?;
        if let Err(e) = std::fs::rename(&new, exe) {
            std::fs::rename(&old, exe)?;
            return Err(e.into());
        }
    } else {
        std::fs::rename(&new, exe)?;
    }
    Ok(())
}

async fn download_and_apply(release: Release) -> Result<Applied> {
    let kind = install_kind();
    let version = &release.version;
    let name = asset_name(kind, version)?;
    let bytes = download(&release, &name).await?;
    let exe = std::env::current_exe()?;
    let dir = download_dir();
    std::fs::create_dir_all(&dir)?;
    let file = dir.join(&name);
    match kind {
        Install::WindowsSetup => {
            std::fs::write(&file, bytes)?;
            // インストーラーが終了を待ち、入れ替えてから起動し直す
            Command::new(&file).args(["/S", "/UPDATE"]).spawn()?;
            Ok(Applied::Quit)
        }
        Install::MacPkg => {
            std::fs::write(&file, bytes)?;
            if !Command::new("open").arg(&file).status()?.success() {
                bail!("インストーラーを開けません");
            }
            Ok(Applied::Quit)
        }
        Install::Portable => {
            let stem = name.trim_end_matches(".zip").trim_end_matches(".tar.gz");
            let binary = if cfg!(windows) {
                extract_zip(bytes, &format!("{stem}/aburio.exe"))?
            } else {
                std::fs::write(&file, bytes)?;
                extract_tar(&file, &format!("{stem}/aburio"))?
            };
            replace(&exe, &binary)?;
            Ok(Applied::Restart(exe))
        }
        Install::Manual | Install::Managed => bail!("この環境は自動で更新できません"),
    }
}

/// 呼び出し元がキャンセルされても適用は最後まで行う
pub async fn apply(release: Release) -> Result<Applied> {
    net::runtime().spawn(download_and_apply(release)).await?
}

#[cfg(test)]
mod tests {
    use super::*;
    use ring::signature::{Ed25519KeyPair, KeyPair};

    #[test]
    fn compares_versions_numerically() {
        assert!(parse_version("0.10.0") > parse_version("0.9.9"));
        assert_eq!(parse_version("1.2"), None);
        assert_eq!(parse_version("1.2.3.4"), None);
        assert_eq!(parse_version("1.2.x"), None);
    }

    #[test]
    fn reads_version_from_sums() {
        let sums = "abc  aburio-0.3.0-1.x86_64.rpm\nabc  aburio-0.3.0-linux-x86_64.tar.gz\n";
        assert_eq!(release_version(sums), Some("0.3.0"));
        assert_eq!(release_version(""), None);
    }

    #[test]
    fn rejects_modified_sums() {
        let key = Ed25519KeyPair::from_seed_unchecked(&[7; 32]).unwrap();
        let public = key.public_key().as_ref();
        let signature = key.sign(b"sums");
        assert!(verify(public, b"sums", signature.as_ref()).is_ok());
        assert!(verify(public, b"other", signature.as_ref()).is_err());
    }
}
