#![allow(dead_code)]

//! 离线更新器（1.2.8）。
//!
//! 1.2.8 更新器保持离线：只扫描本地 `\updates\*.updpkg` 与已缓存的更新包。
//! 在线 GitHub Releases 检测不再可用；界面保留“检查更新/应用本地包”入口。

use crate::fs::{self, Str80};
use crate::version::{UPDATE_DIR, VERSION_MAJOR, VERSION_MINOR, VERSION_PATCH};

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

pub enum Check {
    Latest(u32, u32, u32),
    Available(Release),
    Error(u32),
}

pub unsafe fn check_update() -> Check {
    let local = local_code();
    let mut pkg = Release::empty();
    if let Some(code) = scan_local_packages(&mut pkg) {
        if code > local {
            return Check::Available(pkg);
        }
        return Check::Latest(pkg.major, pkg.minor, pkg.patch);
    }
    Check::Latest(VERSION_MAJOR, VERSION_MINOR, VERSION_PATCH)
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
    let mut src = Str80::empty();
    if rel.url_len > 0 && rel.url[0] == b'\\' {
        src.push_str(core::str::from_utf8_unchecked(&rel.url[..rel.url_len]));
    } else if let Some(p) = local_pkg_for(rel.version_code()) {
        src = p;
    } else {
        /* 1.2.8 未实现 TCP/HTTPS，且本地没有对应更新包。 */
        return 21;
    }
    let code = fs::apply_update_file(fs::usr_vol(), src.as_str());
    if code != 4 && code != 1 {
        return code;
    }
    if let Some(p) = local_pkg_for(rel.version_code()) {
        return fs::apply_update_file(fs::usr_vol(), p.as_str());
    }
    code
}