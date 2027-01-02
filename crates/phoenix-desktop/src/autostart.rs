use std::io;
use std::path::{Path, PathBuf};

#[cfg(not(windows))]
pub const FILE_NAME: &str = "discord-phoenix.desktop";
pub const DIR_ENV: &str = "PHOENIX_AUTOSTART_DIR";

#[cfg(not(windows))]
pub fn dir() -> Option<PathBuf> {
    if let Some(d) = phoenix_base::paths::env_dir(DIR_ENV).filter(|d| !d.is_empty()) {
        return Some(PathBuf::from(d));
    }
    Some(phoenix_base::paths::config_home()?.join("autostart"))
}

fn exec_arg(exe: &Path) -> String {
    let s = exe.to_string_lossy();
    if !s.chars().any(|c| c.is_whitespace() || "\"'\\><~|&;$*?#()`".contains(c)) {
        return s.into_owned();
    }
    let mut out = String::with_capacity(s.len() + 2);
    out.push('"');
    for c in s.chars() {
        if matches!(c, '"' | '`' | '$' | '\\') {
            out.push('\\');
        }
        out.push(c);
    }
    out.push('"');
    out
}

pub fn entry(exe: &Path) -> String {
    let name = exe.file_stem().map(|n| n.to_string_lossy().into_owned()).unwrap_or_else(|| phoenix_base::APP_ID.to_owned());
    format!(
        "[Desktop Entry]\nType=Application\nExec={}\nHidden=false\nNoDisplay=false\nName={name}\nIcon={}\nComment=Text and voice chat for gamers.\nX-GNOME-Autostart-enabled=true\n",
        exec_arg(exe),
        phoenix_base::APP_ID,
    )
}

pub fn is_installed_in(dir: &Path) -> bool {
    dir.join(FILE_NAME).is_file()
}

#[cfg(not(windows))]
pub fn install_in(dir: &Path, exe: &Path) -> io::Result<()> {
    std::fs::create_dir_all(dir)?;
    let path = dir.join(FILE_NAME);
    let tmp = dir.join(format!(".{FILE_NAME}.tmp"));
    std::fs::write(&tmp, entry(exe))?;
    std::fs::rename(tmp, path)
}

pub fn uninstall_in(dir: &Path) -> io::Result<()> {
    match std::fs::remove_file(dir.join(FILE_NAME)) {
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(()),
        r => r,
    }
}

pub fn is_installed() -> bool {
    dir().is_some_and(|d| is_installed_in(&d))
}

pub fn configure(on: bool) -> io::Result<()> {
    let d = dir().ok_or_else(|| io::Error::other("Startup folder unavailable"))?;
    if on { install_in(&d, &std::env::current_exe()?) } else { uninstall_in(&d) }
}

pub fn set(on: bool) {
    let res = configure(on);
    if let Err(e) = res {
        tracing::warn!("autostart: {e}");
    }
}

#[cfg(not(windows))]
pub fn refresh() {
    let Some(d) = dir() else { return };
    if is_installed_in(&d)
        && let Ok(exe) = std::env::current_exe()
        && std::fs::read_to_string(d.join(FILE_NAME)).ok().as_deref() != Some(entry(&exe).as_str())
    {
        let _ = install_in(&d, &exe);
    }
}

#[cfg(windows)]
pub const FILE_NAME: &str = "Discord Phoenix.lnk";

#[cfg(windows)]
pub fn dir() -> Option<PathBuf> {
    if phoenix_base::paths::is_sandboxed() { return None; }
    if let Some(d) = phoenix_base::paths::env_dir(DIR_ENV).filter(|d| !d.is_empty()) {
        return Some(PathBuf::from(d));
    }
    Some(PathBuf::from(std::env::var_os("APPDATA")?).join(r"Microsoft\Windows\Start Menu\Programs\Startup"))
}

#[cfg(windows)]
pub fn install_in(dir: &Path, exe: &Path) -> io::Result<()> {
    use windows::{
        Win32::{System::Com::{CLSCTX_INPROC_SERVER, COINIT_APARTMENTTHREADED, CoCreateInstance, CoInitializeEx, CoUninitialize, IPersistFile},
                UI::Shell::{IShellLinkW, ShellLink}},
        core::{HSTRING, Interface},
    };
    if dir.join("discord-phoenix.exe").exists() {
        return Err(io::Error::new(io::ErrorKind::AlreadyExists, "Move the manual Phoenix executable out of Startup first"));
    }
    std::fs::create_dir_all(dir)?;
    let path = dir.join(FILE_NAME);
    // SAFETY: all COM objects are released on their creating thread before uninitialization.
    unsafe {
        let init = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        let result = (|| -> windows::core::Result<()> {
            let link: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER)?;
            link.SetPath(&HSTRING::from(exe.as_os_str()))?;
            if let Some(parent) = exe.parent() {
                link.SetWorkingDirectory(&HSTRING::from(parent.as_os_str()))?;
            }
            link.SetDescription(&HSTRING::from("Discord Phoenix"))?;
            let file: IPersistFile = link.cast()?;
            file.Save(&HSTRING::from(path.as_os_str()), true)
        })();
        if init.is_ok() { CoUninitialize(); }
        result.map_err(io::Error::other)
    }
}

#[cfg(windows)]
pub fn refresh() {
    if is_installed() { set(true); }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_dir(tag: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("phoenix-autostart-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        d
    }

    #[cfg(windows)]
    #[test]
    fn startup_shortcut_roundtrip() {
        let d = temp_dir("shortcut");
        let exe = std::env::current_exe().unwrap();
        install_in(&d, &exe).unwrap();
        install_in(&d, &exe).unwrap();
        assert!(is_installed_in(&d));
        uninstall_in(&d).unwrap();
        assert!(!is_installed_in(&d));
        std::fs::write(d.join("discord-phoenix.exe"), b"manual").unwrap();
        assert!(install_in(&d, &exe).is_err());
        assert!(!is_installed_in(&d));
        std::fs::remove_dir_all(d).unwrap();
    }

    #[test]
    #[cfg(not(windows))]
    fn entry_matches_the_client_layout() {
        let e = entry(Path::new("/opt/phoenix/discord-phoenix"));
        assert_eq!(
            e,
            "[Desktop Entry]\nType=Application\nExec=/opt/phoenix/discord-phoenix\nHidden=false\nNoDisplay=false\nName=discord-phoenix\nIcon=discord-phoenix\nComment=Text and voice chat for gamers.\nX-GNOME-Autostart-enabled=true\n"
        );
        assert!(entry(Path::new("/home/a b/my \"app\"")).contains("Exec=\"/home/a b/my \\\"app\\\"\"\n"));
    }

    #[test]
    #[cfg(not(windows))]
    fn install_and_uninstall_in_a_temp_dir() {
        let d = temp_dir("roundtrip");
        assert!(!is_installed_in(&d));
        install_in(&d, Path::new("/usr/bin/discord-phoenix")).unwrap();
        assert!(is_installed_in(&d));
        assert!(std::fs::read_to_string(d.join(FILE_NAME)).unwrap().contains("Exec=/usr/bin/discord-phoenix\n"));
        uninstall_in(&d).unwrap();
        assert!(!is_installed_in(&d));
        uninstall_in(&d).unwrap();
        let _ = std::fs::remove_dir_all(&d);
    }
}
