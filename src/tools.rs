//! yt-dlpとDeno(JSランタイム)をアプリ専用の場所に導入・更新する

use std::{
    io::{Cursor, Read},
    path::{Path, PathBuf},
    time::Duration,
};

use anyhow::{Context as _, Result, bail};
use sha2::{Digest, Sha256};
use tokio::sync::Mutex;

const YTDLP_RELEASE: &str = "https://github.com/yt-dlp/yt-dlp/releases/latest/download";
const DENO_RELEASE: &str = "https://github.com/denoland/deno/releases/latest/download";
const MARKER: &str = ".installed";
const UPDATE_INTERVAL: Duration = Duration::from_secs(3 * 24 * 60 * 60);

pub struct Tools {
    pub ytdlp: PathBuf,
    pub deno: PathBuf,
}

fn ytdlp_asset() -> Result<&'static str> {
    use std::env::consts::{ARCH, OS};
    Ok(match (OS, ARCH) {
        ("linux", "x86_64") if cfg!(target_env = "musl") => "yt-dlp_musllinux.zip",
        ("linux", "x86_64") => "yt-dlp_linux.zip",
        ("linux", "aarch64") if cfg!(target_env = "musl") => "yt-dlp_musllinux_aarch64.zip",
        ("linux", "aarch64") => "yt-dlp_linux_aarch64.zip",
        ("windows", "x86_64") => "yt-dlp_win.zip",
        ("windows", "aarch64") => "yt-dlp_win_arm64.zip",
        ("macos", _) => "yt-dlp_macos.zip",
        _ => bail!("未対応の環境です: {OS} {ARCH}"),
    })
}

fn deno_asset() -> Result<&'static str> {
    use std::env::consts::{ARCH, OS};
    Ok(match (OS, ARCH) {
        ("linux", "x86_64") => "deno-x86_64-unknown-linux-gnu.zip",
        ("linux", "aarch64") => "deno-aarch64-unknown-linux-gnu.zip",
        ("windows", "x86_64") => "deno-x86_64-pc-windows-msvc.zip",
        ("windows", "aarch64") => "deno-aarch64-pc-windows-msvc.zip",
        ("macos", "x86_64") => "deno-x86_64-apple-darwin.zip",
        ("macos", "aarch64") => "deno-aarch64-apple-darwin.zip",
        _ => bail!("未対応の環境です: {OS} {ARCH}"),
    })
}

fn exe(name: &str) -> String {
    format!("{name}{}", std::env::consts::EXE_SUFFIX)
}

fn bin_dir() -> PathBuf {
    dirs::data_dir().unwrap_or_default().join("aburio/bin")
}

/// `ハッシュ ファイル名`形式とPowerShellの`Hash : ...`形式に対応
pub(crate) fn find_hash(sums: &str, name: &str) -> Option<String> {
    let is_hash = |s: &&str| s.len() == 64 && s.bytes().all(|b| b.is_ascii_hexdigit());
    let named = sums.lines().find_map(|line| {
        let mut words = line.split_whitespace();
        let hash = words.next()?;
        (words.next()?.trim_start_matches('*') == name).then_some(hash)
    });
    named
        .filter(is_hash)
        .or_else(|| {
            let mut lines = sums.lines().filter(|l| l.trim_start().starts_with("Hash"));
            lines.next()?.split_whitespace().last().filter(is_hash)
        })
        .map(str::to_ascii_lowercase)
}

pub(crate) fn sha256(bytes: &[u8]) -> String {
    Sha256::digest(bytes)
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}

pub(crate) async fn get(url: &str) -> Result<Vec<u8>> {
    let response = reqwest::get(url).await?.error_for_status()?;
    Ok(response.bytes().await?.to_vec())
}

async fn download_verified(url: &str, sums_url: &str, name: &str) -> Result<Vec<u8>> {
    let sums = String::from_utf8(get(sums_url).await?)?;
    let expected = find_hash(&sums, name).context("チェックサムがありません")?;
    let bytes = get(url).await?;
    if sha256(&bytes) != expected {
        bail!("{name}のチェックサムが一致しません");
    }
    Ok(bytes)
}

fn write_executable(path: &Path, bytes: &[u8]) -> Result<()> {
    std::fs::create_dir_all(path.parent().context("保存先が不正です")?)?;
    let tmp = path.with_extension("tmp");
    std::fs::write(&tmp, bytes)?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&tmp, std::fs::Permissions::from_mode(0o755))?;
    }
    std::fs::rename(&tmp, path)?;
    Ok(())
}

/// 起動のたびに展開する単一ファイル版は遅いので、展開済みの版を置く。
/// `marker`にはzipのハッシュと実行ファイル名を記録する
async fn install_ytdlp(dir: &Path) -> Result<()> {
    let name = ytdlp_asset()?;
    let sums_url = format!("{YTDLP_RELEASE}/SHA2-256SUMS");
    let marker = dir.join(MARKER);
    if let Ok(current) = std::fs::read_to_string(&marker) {
        let sums = String::from_utf8(get(&sums_url).await?)?;
        if find_hash(&sums, name).as_deref() == current.lines().next() {
            // 最新なので確認日時だけ更新する
            std::fs::write(&marker, current)?;
            return Ok(());
        }
    }
    let url = format!("{YTDLP_RELEASE}/{name}");
    let zip = download_verified(&url, &sums_url, name).await?;
    let hash = sha256(&zip);
    let mut archive = zip::ZipArchive::new(Cursor::new(zip))?;
    let program = archive
        .file_names()
        .filter_map(Result::ok)
        .find(|n| !n.contains('/'))
        .context("実行ファイルがありません")?
        .into_owned();
    let (tmp, old) = (dir.with_extension("tmp"), dir.with_extension("old"));
    let _ = std::fs::remove_dir_all(&tmp);
    let _ = std::fs::remove_dir_all(&old);
    archive.extract(&tmp)?;
    std::fs::write(tmp.join(MARKER), format!("{hash}\n{program}\n"))?;
    if dir.exists() {
        std::fs::rename(dir, &old)?;
    }
    std::fs::rename(&tmp, dir)?;
    let _ = std::fs::remove_dir_all(&old);
    Ok(())
}

fn installed_ytdlp(dir: &Path) -> Option<PathBuf> {
    let marker = std::fs::read_to_string(dir.join(MARKER)).ok()?;
    let path = dir.join(marker.lines().nth(1)?);
    path.exists().then_some(path)
}

async fn install_deno(path: &Path) -> Result<()> {
    let name = deno_asset()?;
    let url = format!("{DENO_RELEASE}/{name}");
    let zip = download_verified(&url, &format!("{url}.sha256sum"), name).await?;
    let mut archive = zip::ZipArchive::new(Cursor::new(zip))?;
    let mut bytes = Vec::new();
    archive.by_name(&exe("deno"))?.read_to_end(&mut bytes)?;
    write_executable(path, &bytes)
}

fn is_stale(path: &Path) -> bool {
    std::fs::metadata(path)
        .and_then(|m| m.modified())
        .ok()
        .and_then(|t| t.elapsed().ok())
        .is_none_or(|age| age > UPDATE_INTERVAL)
}

/// `update`はyt-dlpの更新を強制的に確認する
async fn install(update: bool) -> Result<Tools> {
    static LOCK: Mutex<()> = Mutex::const_new(());
    let _guard = LOCK.lock().await;

    let ytdlp = match std::env::var_os("ABURIO_YTDLP") {
        Some(path) => path.into(),
        None => {
            let dir = bin_dir().join("yt-dlp-dist");
            if installed_ytdlp(&dir).is_none() {
                install_ytdlp(&dir)
                    .await
                    .context("yt-dlpの取得に失敗しました")?;
                // 以前の単一ファイル版を消す
                let _ = std::fs::remove_file(bin_dir().join(exe("yt-dlp")));
            } else if (update || is_stale(&dir.join(MARKER)))
                && let Err(e) = install_ytdlp(&dir).await
            {
                // 更新できなくても手元の版で続行する
                eprintln!("yt-dlpを更新できません: {e:#}");
            }
            installed_ytdlp(&dir).context("yt-dlpがありません")?
        }
    };
    let deno = match std::env::var_os("ABURIO_DENO") {
        Some(path) => path.into(),
        None => {
            let path = bin_dir().join(exe("deno"));
            if !path.exists() {
                install_deno(&path)
                    .await
                    .context("Denoの取得に失敗しました")?;
            }
            path
        }
    };
    Ok(Tools { ytdlp, deno })
}

/// 呼び出し元がキャンセルされても導入は最後まで行う
pub async fn ensure(update: bool) -> Result<Tools> {
    crate::net::runtime().spawn(install(update)).await?
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_both_checksum_formats() {
        let (a, b) = ("a".repeat(64), "B".repeat(64));
        let sums = format!("{b}  yt-dlp\n{a}  yt-dlp_linux\n");
        assert_eq!(find_hash(&sums, "yt-dlp_linux"), Some(a));
        let windows = format!("\nAlgorithm : SHA256\nHash      : {b}\nPath      : C:\\x.zip\n");
        assert_eq!(find_hash(&windows, "x.zip"), Some("b".repeat(64)));
        assert_eq!(find_hash("", "x.zip"), None);
    }
}
