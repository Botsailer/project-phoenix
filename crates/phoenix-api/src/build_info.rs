use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::props::{
    DEFAULT_BUILD_NUMBER, DEFAULT_CHROME_VERSION, DEFAULT_CLIENT_VERSION, DEFAULT_ELECTRON_VERSION,
};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BuildInfo {
    pub build_number: u64,
    pub client_version: String,
    pub electron_version: String,
    pub chrome_version: String,
    pub release_channel: String,
    #[serde(default)]
    pub native_build_number: Option<u64>,
}

impl Default for BuildInfo {
    fn default() -> Self {
        Self {
            build_number: DEFAULT_BUILD_NUMBER,
            client_version: DEFAULT_CLIENT_VERSION.into(),
            electron_version: DEFAULT_ELECTRON_VERSION.into(),
            chrome_version: DEFAULT_CHROME_VERSION.into(),
            release_channel: "stable".into(),
            native_build_number: None,
        }
    }
}

pub fn discord_config_dirs() -> Vec<PathBuf> {
    let Some(home) = crate::paths::home() else { return Vec::new() };
    let xdg = crate::paths::env_dir("XDG_CONFIG_HOME").map(PathBuf::from).unwrap_or_else(|| home.join(".config"));
    let mut dirs = vec![
        xdg.join("discord"),
        home.join(".var/app/com.discordapp.Discord/config/discord"),
        home.join("snap/discord/current/.config/discord"),
    ];
    if let Some(local) = crate::paths::env_dir("LOCALAPPDATA") {
        dirs.push(PathBuf::from(local).join("Discord"));
    }
    if let Some(roaming) = crate::paths::env_dir("APPDATA") {
        dirs.push(PathBuf::from(roaming).join("discord"));
    }
    dirs.retain(|p| p.is_dir());
    dirs
}

fn cache_file() -> Option<PathBuf> {
    Some(crate::paths::cache_dir()?.join("build_info.json"))
}

fn version_key(v: &str) -> Vec<u64> {
    v.split('.').map(|p| p.parse().unwrap_or(0)).collect()
}

fn valid_version(v: &str) -> bool {
    !v.is_empty() && v.len() < 32 && v.split('.').all(|p| !p.is_empty() && p.bytes().all(|b| b.is_ascii_digit()))
}

fn install_dir(config: &Path) -> Option<PathBuf> {
    let best = std::fs::read_dir(config)
        .ok()?
        .flatten()
        .filter_map(|e| {
            let name = e.file_name().into_string().ok()?;
            let v = name.strip_prefix("app-")?.to_string();
            valid_version(&v).then(|| (version_key(&v), e.path()))
        })
        .max_by(|a, b| a.0.cmp(&b.0))
        .map(|(_, p)| p);
    best.or_else(|| config.join("resources/build_info.json").is_file().then(|| config.to_path_buf()))
}

pub fn parse_build_info_json(s: &str) -> Option<(String, Option<String>)> {
    let v: serde_json::Value = serde_json::from_str(s).ok()?;
    let ver = v.get("version")?.as_str()?.to_string();
    valid_version(&ver).then_some(())?;
    let ch = v.get("releaseChannel").and_then(|c| c.as_str()).map(str::to_string);
    Some((ver, ch))
}

pub fn find_native_build_number(installer_db: &[u8]) -> Option<u64> {
    let needle = b"\"metadata_version\":";
    let mut best = None;
    let mut from = 0;
    while let Some(i) = find(installer_db, needle, from) {
        let start = i + needle.len();
        let digits: Vec<u8> = installer_db[start..].iter().take_while(|c| c.is_ascii_digit()).copied().collect();
        if let Some(n) = std::str::from_utf8(&digits).ok().and_then(|d| d.parse::<u64>().ok()) {
            best = best.max(Some(n));
        }
        from = start;
    }
    best
}

pub fn find_chrome_version(s: &[u8]) -> Option<String> {
    find_version_after(s, b"Chrome/")
}

fn find_version_after(s: &[u8], needle: &[u8]) -> Option<String> {
    let mut from = 0;
    while let Some(i) = find(s, needle, from) {
        let start = i + needle.len();
        let end = s[start..].iter().position(|b| !(b.is_ascii_digit() || *b == b'.')).map_or(s.len(), |n| start + n);
        let v = std::str::from_utf8(&s[start..end]).ok()?.trim_end_matches('.');
        if valid_version(v) && v.contains('.') {
            return Some(v.to_string());
        }
        from = start;
    }
    None
}

pub fn find_build_number(js: &[u8]) -> Option<u64> {
    for needle in [&b"build_number:\""[..], b"buildNumber:\""] {
        let mut from = 0;
        while let Some(i) = find(js, needle, from) {
            let start = i + needle.len();
            let digits: Vec<u8> = js[start..].iter().take_while(|b| b.is_ascii_digit()).copied().collect();
            if (5..=8).contains(&digits.len())
                && js.get(start + digits.len()) == Some(&b'"')
                && let Ok(n) = std::str::from_utf8(&digits).unwrap_or("").parse()
            {
                return Some(n);
            }
            from = start;
        }
    }
    None
}

fn find(h: &[u8], n: &[u8], from: usize) -> Option<usize> {
    if from >= h.len() || n.is_empty() {
        return None;
    }
    h[from..].windows(n.len()).position(|w| w == n).map(|p| p + from)
}

fn align_chrome_version(version: &mut String) {
    if crate::rest::net::CHROME_TLS
        && crate::props::chrome_major(version) != Some(crate::rest::net::CHROME_TLS_MAJOR)
    {
        *version = DEFAULT_CHROME_VERSION.into();
    }
}

pub fn find_asset_scripts(html: &str) -> Vec<String> {
    let mut web = Vec::new();
    let mut other = Vec::new();
    let mut rest = html;
    while let Some(i) = rest.find("/assets/") {
        rest = &rest[i..];
        let end = rest.find(['"', '\'', '<', '>', ' ', '\t', '\r', '\n']).unwrap_or(rest.len());
        let path = &rest[..end];
        rest = &rest[end..];
        if path.ends_with(".js") {
            let owned = path.to_owned();
            if path.starts_with("/assets/web.") {
                if !web.contains(&owned) {
                    web.push(owned);
                }
            } else if !other.contains(&owned) {
                other.push(owned);
            }
        }
    }
    web.extend(other);
    web
}

pub async fn fetch_live_build_number(base: &str) -> Option<u64> {
    let client = crate::rest::net::client();
    let ua = crate::props::ClientProperties::linux_desktop().browser_user_agent;
    let base = base.trim_end_matches('/');
    let html = tokio::time::timeout(
        std::time::Duration::from_secs(10),
        client.get(format!("{base}/app")).header(crate::rest::net::header::USER_AGENT, &ua).send(),
    )
    .await
    .ok()?
    .ok()?
    .text()
    .await
    .ok()?;
    for script in find_asset_scripts(&html).into_iter().take(6) {
        let Ok(Ok(resp)) = tokio::time::timeout(
            std::time::Duration::from_secs(10),
            client.get(format!("{base}{script}")).header(crate::rest::net::header::USER_AGENT, &ua).send(),
        )
        .await
        else {
            continue;
        };
        if let Ok(bytes) = resp.bytes().await
            && let Some(n) = find_build_number(&bytes)
        {
            return Some(n);
        }
    }
    None
}

impl BuildInfo {
    pub fn detect_fast() -> Self {
        let mut b = Self::default();
        if let Some(cached) = cache_file().and_then(|p| std::fs::read(p).ok()).and_then(|s| serde_json::from_slice::<BuildInfo>(&s).ok()) {
            b = cached;
            b.build_number = b.build_number.max(DEFAULT_BUILD_NUMBER);
        }
        for dir in discord_config_dirs() {
            if let Some((ver, ch)) = install_dir(&dir)
                .and_then(|d| std::fs::read_to_string(d.join("resources/build_info.json")).ok())
                .and_then(|s| parse_build_info_json(&s))
            {
                b.client_version = ver;
                if let Some(ch) = ch {
                    b.release_channel = ch;
                }
                if let Some(c) = std::fs::read(dir.join("Preferences")).ok().and_then(|p| find_chrome_version(&p)) {
                    b.chrome_version = c;
                }
                if let Some(n) = std::fs::read(dir.join("installer.db")).ok().and_then(|db| find_native_build_number(&db)) {
                    b.native_build_number = Some(n);
                }
                break;
            }
        }
        align_chrome_version(&mut b.chrome_version);
        b
    }

    pub fn refresh_cache() -> Self {
        let mut b = Self::detect_fast();
        let mut found_local_build = false;
        for dir in discord_config_dirs() {
            let Some(inst) = install_dir(&dir) else { continue };
            if let Some(e) = std::fs::read(inst.join("Discord")).ok().and_then(|bin| find_version_after(&bin, b"Electron v")) {
                b.electron_version = e;
            }
            if let Some(n) = newest_build_number(&dir.join("Cache/Cache_Data")) {
                b.build_number = b.build_number.max(n);
                found_local_build = true;
            }
            break;
        }
        if !found_local_build
            && !crate::paths::is_sandboxed()
            && !crate::offline::active()
            && let Some(n) = crate::net::handle().block_on(fetch_live_build_number("https://discord.com"))
        {
            b.build_number = b.build_number.max(n);
        }
        align_chrome_version(&mut b.chrome_version);
        if let Some(p) = cache_file() {
            let _ = std::fs::create_dir_all(p.parent().unwrap_or(Path::new(".")));
            if let Ok(s) = serde_json::to_vec_pretty(&b) {
                let _ = std::fs::write(p, s);
            }
        }
        b
    }
}

fn newest_build_number(cache: &Path) -> Option<u64> {
    let mut entries: Vec<(std::time::SystemTime, PathBuf)> = std::fs::read_dir(cache)
        .ok()?
        .flatten()
        .filter_map(|e| {
            let m = e.metadata().ok()?;
            if m.is_file() && m.len() > 4096 { Some((m.modified().ok()?, e.path())) } else { None }
        })
        .collect();
    entries.sort_by_key(|e| std::cmp::Reverse(e.0));
    entries.into_iter().find_map(|(_, p)| {
        let mut head = [0u8; 512];
        let n = std::io::Read::read(&mut std::fs::File::open(&p).ok()?, &mut head).ok()?;
        find(&head[..n], b"/assets/", 0)?;
        find(&head[..n], b".js", 0)?;
        find_build_number(&std::fs::read(&p).ok()?)
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_build_info_json() {
        let s = r#"{"releaseChannel":"stable","sentryDist":"stable-linux-x64","version":"1.0.171"}"#;
        assert_eq!(parse_build_info_json(s), Some(("1.0.171".into(), Some("stable".into()))));
        assert_eq!(parse_build_info_json(r#"{"version":"x"}"#), None);
    }

    #[test]
    fn finds_build_number() {
        let js = br#"foo,BUILD_NUMBER="DISCORD_APP_GET_BUILD_NUMBER",x={build_number:"679055",version:"1"}"#;
        assert_eq!(find_build_number(js), Some(679_055));
        assert_eq!(find_build_number(br#"buildNumber:"680001""#), Some(680_001));
        assert_eq!(find_build_number(br#"build_number:"abc""#), None);
    }

    #[test]
    fn finds_native_build_number() {
        let db = br#"\0\0{"modules":["discord_utils"],"metadata_version":99580,"x":1}\0{"metadata_version":99581,"required_update":true}"#;
        assert_eq!(find_native_build_number(db), Some(99_581));
        assert_eq!(find_native_build_number(b"nothing"), None);
    }

    #[test]
    fn finds_versions() {
        assert_eq!(find_chrome_version(b"UA Chrome/152.0.7977.169 Electron"), Some("152.0.7977.169".into()));
        assert_eq!(find_version_after(b"xx Electron v44.10.2\0", b"Electron v"), Some("44.10.2".into()));
        assert_eq!(find_chrome_version(b"Chrome/ nothing"), None);
    }

    #[test]
    fn picks_newest_install_dir() {
        let d = std::env::temp_dir().join(format!("phx-bi-{}", std::process::id()));
        for v in ["app-1.0.99", "app-1.0.170", "app-junk"] {
            std::fs::create_dir_all(d.join(v)).unwrap();
        }
        assert_eq!(install_dir(&d), Some(d.join("app-1.0.170")));
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn props_follow_build_info() {
        let b = BuildInfo { build_number: 700_000, client_version: "1.0.200".into(), electron_version: "45.0.0".into(), chrome_version: "153.0.1.2".into(), release_channel: "stable".into(), native_build_number: Some(99_581) };
        let p = crate::ClientProperties::from_build_info(&b);
        assert_eq!(p.native_build_number, Some(99_581));
        assert_eq!(p.client_build_number, 700_000);
        assert_eq!(p.client_version, "1.0.200");
        assert_eq!(p.browser_version, "45.0.0");
        assert!(p.browser_user_agent.contains("discord/1.0.200 Chrome/153.0.1.2 Electron/45.0.0"));
    }

    #[test]
    fn finds_and_prioritizes_web_asset_scripts() {
        let html = r#"<script src="/assets/1234.aaaa.js"></script><script src="/assets/web.bbbb.js"></script><link href="/assets/main.css">"#;
        assert_eq!(find_asset_scripts(html), vec!["/assets/web.bbbb.js", "/assets/1234.aaaa.js"]);
    }

    #[tokio::test]
    async fn fetches_live_build_number_from_app_scripts() {
        use tokio::io::{AsyncReadExt, AsyncWriteExt};
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        let server = tokio::spawn(async move {
            for _ in 0..2 {
                let (mut sock, _) = listener.accept().await.unwrap();
                let mut buf = [0u8; 4096];
                let n = sock.read(&mut buf).await.unwrap();
                let req = String::from_utf8_lossy(&buf[..n]);
                let body = if req.starts_with("GET /app ") {
                    r#"<html><script src="/assets/web.test123.js"></script></html>"#
                } else {
                    r#"var x={build_number:"701234"};"#
                };
                let resp = format!("HTTP/1.1 200 OK\r\ncontent-length: {}\r\nconnection: close\r\n\r\n{body}", body.len());
                sock.write_all(resp.as_bytes()).await.unwrap();
            }
        });
        let found = fetch_live_build_number(&format!("http://{addr}")).await;
        server.await.unwrap();
        assert_eq!(found, Some(701_234));
    }
}

#[cfg(test)]
mod measure {
    #[test]
    #[ignore]
    fn on_this_machine() {
        let t = std::time::Instant::now();
        let fast = super::BuildInfo::detect_fast();
        let tf = t.elapsed();
        let t = std::time::Instant::now();
        let slow = super::BuildInfo::refresh_cache();
        eprintln!("fast {tf:?} {fast:?}\nslow {:?} {slow:?}", t.elapsed());
    }
}
