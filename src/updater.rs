#![allow(dead_code)]

//! 系统更新器（1.3.0）。
//!
//! 优先通过 HTTPS 拉取 GitHub Releases 最新版本（`/releases/latest`），
//! 解析 `tag_name` 与 `.updpkg` 资产下载地址，并与本地版本号比较；
//! 网络不可用时回退扫描本地 `\updates\*.updpkg`。
//! 下载的更新包写入 `\updates\` 后通过内核更新流程应用。

use crate::fs::{self, Str80};
use crate::version::{RELEASES_API, UPDATE_DIR, VERSION_MAJOR, VERSION_MINOR, VERSION_PATCH};

static mut JSBUF: [u8; 65536] = [0; 65536];
static mut UPDBUF: [u8; 2 * 1024 * 1024] = [0; 2 * 1024 * 1024];

#[derive(Clone, Copy)]
pub struct Release {
    pub major: u32,
    pub minor: u32,
    pub patch: u32,
    pub tag: [u8; 40],
    pub tag_len: usize,
    pub url: [u8; 260],
    pub url_len: usize,
}

impl Release {
    pub fn empty() -> Release {
        Release {
            major: 0,
            minor: 0,
            patch: 0,
            tag: [0; 40],
            tag_len: 0,
            url: [0; 260],
            url_len: 0,
        }
    }
    pub fn version_str(&self, buf: &mut [u8]) -> usize {
        let mut l = hw_num(buf, self.major);
        buf[l] = b'.'; l += 1;
        l += hw_num(&mut buf[l..], self.minor);
        buf[l] = b'.'; l += 1;
        l += hw_num(&mut buf[l..], self.patch);
        l
    }
    pub fn version_code(&self) -> u32 {
        self.major * 10000 + self.minor * 100 + self.patch
    }
}

fn hw_num(buf: &mut [u8], mut v: u32) -> usize {
    if v == 0 {
        buf[0] = b'0';
        return 1;
    }
    let mut tmp = [0u8; 10];
    let mut n = 0;
    while v > 0 {
        tmp[n] = b'0' + (v % 10) as u8;
        v /= 10;
        n += 1;
    }
    let mut i = 0;
    while i < n {
        buf[i] = tmp[n - 1 - i];
        i += 1;
    }
    n
}

pub fn local_code() -> u32 {
    VERSION_MAJOR * 10000 + VERSION_MINOR * 100 + VERSION_PATCH
}

/* ---------------- JSON 极简解析 ---------------- */

unsafe fn find_key_from<'a>(data: &'a [u8], key: &str, from: usize) -> Option<(usize, &'a str)> {
    let mut pat = [0u8; 40];
    let mut pl = 0usize;
    pat[pl] = b'"'; pl += 1;
    for c in key.bytes() {
        if pl < 38 { pat[pl] = c; pl += 1; }
    }
    pat[pl] = b'"'; pl += 1;
    let mut i = from;
    while i + pl + 1 < data.len() {
        let mut k = 0;
        let mut ok = true;
        while k < pl {
            if data[i + k] != pat[k] { ok = false; break; }
            k += 1;
        }
        if ok {
            let mut j = i + pl;
            while j < data.len() && (data[j] == b' ' || data[j] == b':') { j += 1; }
            if j < data.len() && data[j] == b'"' {
                let st = j + 1;
                let mut e = st;
                while e < data.len() && data[e] != b'"' {
                    if data[e] == b'\\' { e += 1; }
                    e += 1;
                }
                if e < data.len() {
                    return Some((i + pl, core::str::from_utf8_unchecked(&data[st..e])));
                }
            }
            return None;
        }
        i += 1;
    }
    None
}

unsafe fn json_str<'a>(data: &'a [u8], key: &str) -> Option<&'a str> {
    match find_key_from(data, key, 0) {
        Some((_, v)) => Some(v),
        None => None,
    }
}

unsafe fn find_updpkg_url<'a>(data: &'a [u8]) -> Option<&'a str> {
    let mut from = 0usize;
    loop {
        let (pos, v) = match unsafe { find_key_from(data, "browser_download_url", from) } {
            Some(v) => v,
            None => return None,
        };
        if v.ends_with(".updpkg") {
            return Some(v);
        }
        from = pos + v.len();
    }
}

fn parse_version(s: &str) -> Option<(u32, u32, u32)> {
    let b = s.as_bytes();
    let mut i = 0;
    while i < b.len() && (b[i] == b'v' || b[i] == b'V') { i += 1; }
    let mut nums = [0u32; 3];
    let mut part = 0usize;
    let mut val = 0u32;
    let mut any = false;
    while i < b.len() {
        let c = b[i];
        if c >= b'0' && c <= b'9' {
            val = val * 10 + (c - b'0') as u32;
            any = true;
        } else if c == b'.' {
            if part >= 2 || !any { return None; }
            nums[part] = val;
            part += 1;
            val = 0;
            any = false;
        } else {
            return None;
        }
        i += 1;
    }
    if !any { return None; }
    nums[part] = val;
    Some((nums[0], nums[1], nums[2]))
}

/* ---------------- 本地更新包 ---------------- */

fn scan_local_packages(out: &mut Release) -> Option<u32> {
    let mut path = Str80::empty();
    path.push_str(UPDATE_DIR);
    let mut ents: [fs::DirEntry; 32] = unsafe { core::mem::zeroed() };
    let n = unsafe { fs::list_dir(fs::usr_vol(), path.as_str(), &mut ents) };
    let mut best = 0u32;
    let mut found = false;
    let mut i = 0;
    while i < n {
        let name = ents[i].name.as_str();
        if name.ends_with(".updpkg") {
            let full = fs::path_join(path.as_str(), name);
            if let Some(len) = unsafe { fs::read_file(fs::usr_vol(), full.as_str()) } {
                let buf = unsafe { fs::rdbuf() };
                let info = unsafe { fs::parse_updpkg(&buf[..len]) };
                if info.valid {
                    let code = info.version;
                    if code > best {
                        best = code;
                        out.major = code / 10000;
                        out.minor = (code / 100) % 100;
                        out.patch = code % 100;
                        out.tag_len = 0;
                        out.url_len = 0;
                        for c in full.as_str().bytes() {
                            if out.url_len < out.url.len() - 1 {
                                out.url[out.url_len] = c;
                                out.url_len += 1;
                            }
                        }
                        found = true;
                    }
                }
            }
        }
        i += 1;
    }
    if found { Some(best) } else { None }
}

/* ---------------- GitHub 在线检测 ---------------- */

/// 通过 `github.com/.../releases/latest` 的 302 重定向获取最新版本号，
/// 不消耗 GitHub API 匿名配额。
unsafe fn fetch_latest(out: &mut Release) -> Option<u32> {
    let js = &mut *core::ptr::addr_of_mut!(JSBUF);
    let (n, rdir, rlen) = crate::netstack::https_once(crate::version::RELEASES_PAGE, js)?;
    let mut ver = [0u8; 24];
    let mut ver_len = 0usize;
    if rlen > 0 {
        /* Location: .../tag/vX.Y.Z */
        let r = &rdir[..rlen.min(rdir.len())];
        let anchor = b"/tag/v";
        let mut i = 0usize;
        while i + 6 <= r.len() {
            if &r[i..i + 6] == anchor {
                let mut st = i + 6;
                let mut e = st;
                while e < r.len() && r[e] != b'/' && r[e] != b'?' { e += 1; }
                while st < e && ver_len < 23 { ver[ver_len] = r[st]; ver_len += 1; st += 1; }
                break;
            }
            i += 1;
        }
    } else if n > 0 {
        /* 直达页面：解析 HTML 中的 releases/tag/vX.Y.Z */
        let data = &js[..n];
        let anchor = b"releases/tag/v";
        let mut i = 0usize;
        while i + 14 <= data.len() {
            if &data[i..i + 14] == anchor {
                let mut st = i + 14;
                let mut e = st;
                while e < data.len() && data[e] != b'"' && data[e] != b'#' { e += 1; }
                while st < e && ver_len < 23 { ver[ver_len] = data[st]; ver_len += 1; st += 1; }
                break;
            }
            i += 1;
        }
    }
    if ver_len == 0 {
        return None;
    }
    let tag = unsafe { core::str::from_utf8_unchecked(&ver[..ver_len]) };
    let (ma, mi, pa) = parse_version(tag)?;
    out.major = ma;
    out.minor = mi;
    out.patch = pa;
    out.tag_len = 0;
    for c in tag.bytes() {
        if out.tag_len < out.tag.len() - 1 {
            out.tag[out.tag_len] = c;
            out.tag_len += 1;
        }
    }
    /* 构造固定名资产下载地址（不受 API 限流）。 */
    out.url_len = 0;
    let base = "https://github.com/lmxdg/HYWOS/releases/download/";
    for c in base.bytes() {
        if out.url_len < out.url.len() - 1 {
            out.url[out.url_len] = c;
            out.url_len += 1;
        }
    }
    for c in "v".bytes() {
        if out.url_len < out.url.len() - 1 { out.url[out.url_len] = c; out.url_len += 1; }
    }
    for c in tag.bytes() {
        if out.url_len < out.url.len() - 1 { out.url[out.url_len] = c; out.url_len += 1; }
    }
    for c in "/hywos-".bytes() {
        if out.url_len < out.url.len() - 1 { out.url[out.url_len] = c; out.url_len += 1; }
    }
    for c in tag.bytes() {
        if out.url_len < out.url.len() - 1 { out.url[out.url_len] = c; out.url_len += 1; }
    }
    for c in "/hywos-".bytes() {
        if out.url_len < out.url.len() - 1 { out.url[out.url_len] = c; out.url_len += 1; }
    }
    for c in tag.bytes() {
        if out.url_len < out.url.len() - 1 { out.url[out.url_len] = c; out.url_len += 1; }
    }
    for c in ".updpkg".bytes() {
        if out.url_len < out.url.len() - 1 { out.url[out.url_len] = c; out.url_len += 1; }
    }
    Some(out.version_code())
}

pub enum Check {
    Latest(u32, u32, u32),
    Available(Release),
    Error(u32),
}

pub unsafe fn check_update() -> Check {
    let local = local_code();
    let mut rel = Release::empty();
    if let Some(code) = fetch_latest(&mut rel) {
        if code > local {
            return Check::Available(rel);
        }
        return Check::Latest(rel.major, rel.minor, rel.patch);
    }
    /* GitHub 不可达：回退本地 .updpkg。 */
    let mut pkg = Release::empty();
    if let Some(code) = scan_local_packages(&mut pkg) {
        if code > local {
            return Check::Available(pkg);
        }
        return Check::Latest(pkg.major, pkg.minor, pkg.patch);
    }
    Check::Error(1)
}

unsafe fn local_pkg_for(version: u32) -> Option<Str80> {
    let mut dir = Str80::empty();
    dir.push_str(UPDATE_DIR);
    let mut ents: [fs::DirEntry; 32] = core::mem::zeroed();
    let n = fs::list_dir(fs::usr_vol(), dir.as_str(), &mut ents);
    let mut i = 0;
    while i < n {
        let name = ents[i].name.as_str();
        let is_pkg = name.ends_with(".updpkg") || name.ends_with(".upd") || name.ends_with(".UPD");
        if is_pkg {
            let full = fs::path_join(dir.as_str(), name);
            if let Some(len) = fs::read_file(fs::usr_vol(), full.as_str()) {
                let buf = fs::rdbuf();
                let info = fs::parse_updpkg(&buf[..len]);
                if info.valid && info.version == version {
                    return Some(full);
                }
            }
        }
        i += 1;
    }
    None
}

pub unsafe fn download_and_apply(rel: &Release) -> u8 {
    /* GitHub 下载地址：HTTPS 拉取 .updpkg 后写入 \updates 并应用。 */
    if rel.url_len > 3 && rel.url[0] == b'h' && rel.url[1] == b't' && rel.url[2] == b't' {
        let url = core::str::from_utf8_unchecked(&rel.url[..rel.url_len]);
        let data = &mut *core::ptr::addr_of_mut!(UPDBUF);
        let n = match crate::netstack::https_fetch(url, data) {
            Some(n) if n > 0 => n,
            _ => return 30,
        };
        let mut name = Str80::empty();
        let mut k = rel.url_len;
        while k > 0 && rel.url[k - 1] != b'/' { k -= 1; }
        let mut i = k;
        while i < rel.url_len && name.len < 60 {
            name.push(rel.url[i]);
            i += 1;
        }
        if name.len == 0 {
            let mut vb = [0u8; 24];
            let vl = rel.version_str(&mut vb);
            let mut j = 0;
            name.push_str("hywos-");
            while j < vl { name.push(vb[j]); j += 1; }
            name.push_str(".updpkg");
        }
        let mut path = Str80::empty();
        path.push_str(UPDATE_DIR);
        path.push_str("\\");
        path.push_str(name.as_str());
        if !fs::write_file(fs::usr_vol(), path.as_str(), &data[..n]) {
            return 12;
        }
        return fs::apply_update_file(fs::usr_vol(), path.as_str());
    }
    /* 本地包路径。 */
    let mut src = Str80::empty();
    if rel.url_len > 0 && rel.url[0] == b'\\' {
        src.push_str(core::str::from_utf8_unchecked(&rel.url[..rel.url_len]));
    } else if let Some(p) = local_pkg_for(rel.version_code()) {
        src = p;
    } else {
        return 21;
    }
    fs::apply_update_file(fs::usr_vol(), src.as_str())
}
