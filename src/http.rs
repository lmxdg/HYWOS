#![allow(dead_code)]

//! HTTP/HTTPS 统一入口（1.3.0）。
//!
//! - `http://` 走自研 e1000 + TCP/IP 栈；
//! - `https://` 走 BearSSL TLS 1.2 + 系统 CA 信任锚，仍使用自研 TCP。
//! 不再依赖 UEFI 固件的 HTTP/TLS 驱动。

pub const ERR_NO_SERVICE: u32 = 1;
pub const ERR_CONNECT: u32 = 2;
pub const ERR_REQUEST: u32 = 3;
pub const ERR_RESPONSE: u32 = 4;
pub const ERR_EMPTY: u32 = 5;
pub const ERR_TOO_BIG: u32 = 6;
pub const ERR_REDIRECT: u32 = 7;

pub unsafe fn get(url: &str, out: &mut [u8]) -> Result<usize, u32> {
    if url.starts_with("https://") {
        match crate::netstack::https_get(url, out) {
            Some(n) => Ok(n),
            None => Err(ERR_CONNECT),
        }
    } else if url.starts_with("http://") {
        match crate::netstack::http_get(url, out) {
            Some(n) => Ok(n),
            None => Err(ERR_REQUEST),
        }
    } else {
        Err(ERR_REQUEST)
    }
}

pub unsafe fn post(url: &str, auth: &[u8], body: &[u8], out: &mut [u8]) -> Result<usize, u32> {
    if url.starts_with("https://") {
        match crate::netstack::https_post(url, auth, body, out) {
            Some(n) => Ok(n),
            None => Err(ERR_REQUEST),
        }
    } else {
        Err(ERR_REQUEST)
    }
}
