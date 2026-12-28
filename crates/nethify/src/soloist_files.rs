//! Soloist'in dosyaları: ilk açılışta ve süresi dolunca Spotify'ın kendi adresinden iner.
//! İndirilen program, Spotify AB imzası Windows'ça doğrulanmadan yerine konmaz.
use nethify_core::user_data;
use std::fs;
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

const FROM: &str = "https://soloist-builds.spotifycdn.com/soloist_release_windows_x86_64.zip";
const MOST: u64 = 100 * 1024 * 1024;

/// Kurulan uygulamanın Soloist klasörü.
pub fn own_dir() -> PathBuf {
    user_data::data_dir().join("soloist")
}

/// `dir` içindeki programı en yeni Soloist ile değiştirir. Girişe dokunmaz.
pub async fn renew(dir: &Path) -> Result<(), String> {
    if cfg!(any(test, feature = "lab")) || !cfg!(windows) {
        return Err("bu derlemede kapali".into());
    }
    let dir = dir.to_owned();
    tokio::task::spawn_blocking(move || renew_now(&dir)).await.map_err(|e| e.to_string())?
}

fn renew_now(dir: &Path) -> Result<(), String> {
    let tmp = dir.join(format!("inen-{}", uuid::Uuid::new_v4()));
    let done = download(&tmp).and_then(|new| put(&new, dir).map_err(|e| format!("yerlestirme: {e}")));
    let _ = fs::remove_dir_all(&tmp);
    done
}

/// Anahtarsız açılan Soloist'in de `veri`de bıraktıkları.
const WITHOUT_KEY: [&str; 6] = ["crashpad", ".device_id", ".lock", "soloist.pid", "ws.addr", "ws.port"];

/// Soloist anahtarı bu klasöre girilmiş mi? Dosyaların içine bakılmaz.
pub fn has_login(dir: &Path) -> bool {
    fs::read_dir(dir.join("veri")).is_ok_and(|files| files.flatten().any(|f| !WITHOUT_KEY.iter().any(|n| f.file_name() == *n)))
}

/// Anahtarı Soloist'in kendisine kaydettirir. Komut satırında görünmesin diye girişinden verilir.
pub fn save_key(dir: &Path, key: &str) -> Result<(), String> {
    fs::create_dir_all(dir.join("veri")).map_err(|e| e.to_string())?;
    let mut cmd = Command::new(dir.join("program").join("soloist.exe"));
    cmd.current_dir(dir).args(["setup-api-key", "--data-dir", "veri"]);
    cmd.stdin(Stdio::piped()).stdout(Stdio::null()).stderr(Stdio::null());
    let mut child = hidden(&mut cmd).spawn().map_err(|e| e.to_string())?;
    let sent = child.stdin.take().map_or(Ok(()), |mut i| i.write_all(format!("{key}\n").as_bytes()));
    for _ in 0..200 {
        match child.try_wait() {
            Ok(None) => std::thread::sleep(std::time::Duration::from_millis(100)),
            Ok(Some(done)) if done.success() => return sent.map_err(|e| e.to_string()),
            Ok(Some(done)) => return Err(format!("cikis {:?}", done.code())),
            Err(e) => return Err(e.to_string()),
        }
    }
    let _ = child.kill();
    let _ = child.wait();
    Err("sure doldu".into())
}

/// Kurulumsuz açılan uygulama, girişi masaüstündeki kısayolun gösterdiği kopyadan alır.
pub fn adopt_from_shortcut() {
    #[cfg(windows)]
    if !cfg!(any(test, feature = "lab")) && !has_login(&own_dir()) {
        if let Some(Err(e)) = crate::setup::install::other_copy().map(|exe| adopt(&exe)) {
            crate::soloist::log(&format!("eski giris alinamadi: {e}"));
        }
    }
}

/// İndirir, açar, imzasını denetler. Yeni program klasörünü döndürür.
fn download(tmp: &Path) -> Result<PathBuf, String> {
    let new = tmp.join("program");
    fs::create_dir_all(&new).map_err(|e| e.to_string())?;
    let zip = tmp.join("soloist.zip");
    let answer = crate::updater::http_client(900)?.get(FROM).send().and_then(|a| a.error_for_status()).map_err(|e| e.to_string())?;
    let mut file = fs::File::create(&zip).map_err(|e| e.to_string())?;
    let size = io::copy(&mut answer.take(MOST), &mut file).map_err(|e| e.to_string())?;
    if size == MOST {
        return Err("dosya beklenenden buyuk".into());
    }
    file.flush().and_then(|_| file.sync_all()).map_err(|e| e.to_string())?;
    drop(file);
    let system = PathBuf::from(std::env::var_os("SystemRoot").ok_or("SystemRoot yok")?).join("System32");
    let opened = hidden(Command::new(system.join("tar.exe")).arg("-xf").arg(&zip).arg("-C").arg(&new)).output();
    if !opened.is_ok_and(|o| o.status.success()) {
        return Err("paket acilamadi".into());
    }
    signed_by_spotify(&system, &new.join("soloist.exe"))?;
    Ok(new)
}

fn signed_by_spotify(system: &Path, exe: &Path) -> Result<(), String> {
    let check = r#"
        $s = Get-AuthenticodeSignature -LiteralPath $env:NETHIFY_DOSYA
        if ($s.Status -eq 'Valid' -and $s.SignerCertificate.Subject -match '(^|, )O=Spotify AB(,|$)') { exit 0 }
        exit 3"#;
    let out = hidden(
        Command::new(system.join(r"WindowsPowerShell\v1.0\powershell.exe"))
            .args(["-NoProfile", "-NonInteractive", "-Command", check])
            .env("NETHIFY_DOSYA", exe)
            .env_remove("PSModulePath"),
    )
    .output()
    .map_err(|e| e.to_string())?;
    if out.status.success() { Ok(()) } else { Err("Spotify AB imzasi dogrulanamadi".into()) }
}

fn hidden(cmd: &mut Command) -> &mut Command {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x0800_0000);
    }
    cmd
}

/// Yeni programı yerine koyar; olmazsa eskisi geri gelir.
fn put(new: &Path, dir: &Path) -> io::Result<()> {
    let (now, old) = (dir.join("program"), dir.join("program-eski"));
    if old.exists() {
        fs::remove_dir_all(&old)?;
    }
    let had = now.exists();
    if had {
        fs::rename(&now, &old)?;
    }
    if let Err(e) = fs::rename(new, &now) {
        if had {
            let _ = fs::rename(&old, &now);
        }
        return Err(e);
    }
    let _ = fs::remove_dir_all(&old);
    Ok(())
}

/// Elle açılan kopyanın (`exe`) yanındaki Soloist'i, girişiyle birlikte kurulan uygulamaya kopyalar.
#[cfg(windows)]
pub fn adopt(exe: &Path) -> io::Result<()> {
    let found = exe.ancestors().skip(1).map(|d| d.join("soloist")).find(|d| d.join("program").join("soloist.exe").is_file());
    match found {
        Some(from) => {
            // Uygulaması kapanınca Soloist açık kalabilir ve giriş dosyalarını tutar.
            if !has_login(&own_dir()) {
                crate::soloist::stop_left(&from);
            }
            copy_to(&from, &own_dir())
        }
        None => Ok(()),
    }
}

fn copy_to(from: &Path, to: &Path) -> io::Result<()> {
    if has_login(to) || from == to {
        return Ok(());
    }
    let tmp = to.with_file_name(format!("soloist-{}", uuid::Uuid::new_v4()));
    let done = (|| {
        for part in ["program", "veri"] {
            if from.join(part).is_dir() {
                copy_dir(&from.join(part), &tmp.join(part))?;
            }
        }
        if to.exists() {
            fs::remove_dir_all(to)?;
        }
        fs::rename(&tmp, to)
    })();
    if done.is_err() {
        let _ = fs::remove_dir_all(&tmp);
    }
    done
}

fn copy_dir(from: &Path, to: &Path) -> io::Result<()> {
    fs::create_dir_all(to)?;
    for entry in fs::read_dir(from)? {
        let entry = entry?;
        let target = to.join(entry.file_name());
        if entry.file_type()?.is_dir() {
            copy_dir(&entry.path(), &target)?;
        } else {
            fs::copy(entry.path(), target)?;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp() -> PathBuf {
        std::env::temp_dir().join(format!("nethify-soloist-{}", uuid::Uuid::new_v4()))
    }

    #[test]
    fn the_login_comes_along_once() {
        let dir = temp();
        let (from, to) = (dir.join("eski"), dir.join("yeni"));
        fs::create_dir_all(from.join("veri").join("alt")).unwrap();
        fs::create_dir_all(from.join("program")).unwrap();
        fs::create_dir_all(from.join("onbellek")).unwrap();
        fs::write(from.join("veri").join("alt").join("a"), "1").unwrap();
        // Anahtarsız bir ilk açılıştan kalan klasör engel olmaz.
        fs::create_dir_all(to.join("veri").join("crashpad")).unwrap();
        fs::write(to.join("veri").join(".lock"), "").unwrap();
        fs::write(to.join("veri").join(".device_id"), "x").unwrap();
        assert!(!has_login(&to) && has_login(&from));
        copy_to(&from, &to).unwrap();
        assert_eq!(fs::read_to_string(to.join("veri").join("alt").join("a")).unwrap(), "1");
        assert!(!to.join("onbellek").exists() && from.join("veri").exists());
        fs::write(from.join("veri").join("alt").join("a"), "2").unwrap();
        copy_to(&from, &to).unwrap();
        assert_eq!(fs::read_to_string(to.join("veri").join("alt").join("a")).unwrap(), "1");
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn a_new_program_replaces_the_old_one_and_keeps_the_login() {
        let dir = temp();
        for (path, text) in [("program", "eski"), ("yeni", "yeni"), ("veri", "giris")] {
            fs::create_dir_all(dir.join(path)).unwrap();
            fs::write(dir.join(path).join("x"), text).unwrap();
        }
        put(&dir.join("yeni"), &dir).unwrap();
        assert_eq!(fs::read_to_string(dir.join("program").join("x")).unwrap(), "yeni");
        assert_eq!(fs::read_to_string(dir.join("veri").join("x")).unwrap(), "giris");
        assert!(!dir.join("program-eski").exists());
        put(&dir.join("yok"), &dir).unwrap_err();
        assert_eq!(fs::read_to_string(dir.join("program").join("x")).unwrap(), "yeni");
        fs::remove_dir_all(dir).unwrap();
    }

    /// Gerçek adresten indirip gerçek imzaya bakar.
    #[cfg(windows)]
    #[test]
    #[ignore = "internet ister"]
    fn the_real_download_is_signed() {
        let dir = temp();
        // Boş klasörden başlayan, kurulumsuz ilk açılış.
        renew_now(&dir).unwrap();
        let new = dir.join("program");
        assert_eq!(fs::read_dir(&dir).unwrap().count(), 1);
        assert!(!has_login(&dir));
        let system = PathBuf::from(std::env::var_os("SystemRoot").unwrap()).join("System32");
        assert!(signed_by_spotify(&system, &system.join("notepad.exe")).is_err());
        assert!(new.join("soloist.exe").is_file());
        fs::remove_dir_all(dir).unwrap();
    }
}
