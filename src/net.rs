#![allow(dead_code)]

//! Intel e1000（82540EM / 82574L 兼容）以太网驱动。
//!
//! 1.2.8 重新引入 e1000；1.2.9 在网络栈上补齐 TCP/HTTP/HTTPS（BearSSL TLS）。
//! PCI 枚举 -> MMIO -> TX/RX 描述符环 -> 以太网帧收发。
//! DHCP/DNS 在 `netstack.rs` 中实现。

use crate::efi::*;
use crate::port::*;

pub const KIND_NONE: u8 = 0;
pub const KIND_E1000: u8 = 1;

pub struct Nic {
    pub present: bool,
    pub kind: u8,
    pub name: &'static str,
    pub mac: [u8; 6],
    pub link: bool,
    pub tx: u32,
    pub rx: u32,
    pub ip: [u8; 4],
    pub gw: [u8; 4],
    pub arp_ok: bool,
    pub arp_mac: [u8; 6],
}

static mut NIC: Nic = Nic {
    present: false,
    kind: KIND_NONE,
    name: "未发现网卡",
    mac: [0; 6],
    link: false,
    tx: 0,
    rx: 0,
    ip: [0, 0, 0, 0],
    gw: [0, 0, 0, 0],
    arp_ok: false,
    arp_mac: [0; 6],
};

pub unsafe fn set_ip(ip: [u8; 4], gw: [u8; 4]) {
    let n = &mut *core::ptr::addr_of_mut!(NIC);
    n.ip = ip;
    n.gw = gw;
}

pub fn info() -> &'static Nic {
    unsafe { &*core::ptr::addr_of!(NIC) }
}

#[repr(C, align(4096))]
struct P32K([u8; 32768]);

#[derive(Clone, Copy)]
#[repr(C)]
struct TxD {
    addr: u64,
    len: u16,
    cso: u8,
    cmd: u8,
    status: u8,
    css: u8,
    special: u16,
}

#[derive(Clone, Copy)]
#[repr(C)]
struct RxD {
    addr: u64,
    len: u16,
    csum: u16,
    status: u8,
    err: u8,
    special: u16,
}

#[repr(C, align(128))]
struct TxdRing([TxD; 8]);
#[repr(C, align(128))]
struct RxdRing([RxD; 32]);

static mut E_TXD: TxdRing = TxdRing([TxD { addr: 0, len: 0, cso: 0, cmd: 0, status: 0, css: 0, special: 0 }; 8]);
static mut E_RXD: RxdRing = RxdRing([RxD { addr: 0, len: 0, csum: 0, status: 0, err: 0, special: 0 }; 32]);
static mut E_TXB: P32K = P32K([0; 32768]);
static mut E_RXB: P32K = P32K([0; 32768]);
static mut E_TX_TAIL: usize = 0;
static mut E_RX_TAIL: usize = 0;
static mut MMIO: *mut u32 = core::ptr::null_mut();

fn phys_u32(p: *const u8) -> u32 {
    p as usize as u32
}

unsafe fn mr(off: u32) -> u32 {
    core::ptr::read_volatile((MMIO as usize + off as usize) as *const u32)
}

unsafe fn mw(off: u32, v: u32) {
    core::ptr::write_volatile((MMIO as usize + off as usize) as *mut u32, v);
}

fn delay_ms(ms: usize) {
    unsafe { bs_stall(ms * 1000) }
}

pub unsafe fn init() -> bool {
    e1000_init()
}

pub unsafe fn reset_stats() {
    let n = &mut *core::ptr::addr_of_mut!(NIC);
    n.tx = 0;
    n.rx = 0;
}

unsafe fn e1000_init() -> bool {
    let d = match find(0x8086, 0x100E)
        .or_else(|| find(0x8086, 0x100F))
        .or_else(|| find(0x8086, 0x10D3))
        .or_else(|| find(0x8086, 0x153A))
    {
        Some(d) => d,
        None => return false,
    };
    let (io, base) = bar(&d, 0);
    if io || base == 0 {
        return false;
    }
    if base >> 32 != 0 {
        serial_print("[net] e1000 BAR above 4GiB, unsupported");
        return false;
    }
    enable_bus_master(&d);
    MMIO = base as *mut u32;

    /* 复位设备，等待 EEPROM/链路稳定。 */
    mw(0x0000, 0x0400_0000);
    delay_ms(10);
    mw(0x0000, 0x0000_0002);
    delay_ms(5);

    let ral = mr(0x5400);
    let rah = mr(0x5404);
    let mut mac = [0u8; 6];
    mac[0] = ral as u8;
    mac[1] = (ral >> 8) as u8;
    mac[2] = (ral >> 16) as u8;
    mac[3] = (ral >> 24) as u8;
    mac[4] = rah as u8;
    mac[5] = (rah >> 8) as u8;
    if mac == [0; 6] || mac == [0xff; 6] {
        mac = [0x52, 0x54, 0x00, 0x12, 0x34, 0x56];
    }
    mw(0x5400, ral);
    mw(0x5404, rah | 0x8000_0000);

    let rxd = core::ptr::addr_of_mut!(E_RXD) as *mut RxD;
    let rxbuf = core::ptr::addr_of_mut!(E_RXB) as *mut u8;
    let mut i = 0;
    while i < 32 {
        let dd = &mut *rxd.add(i);
        dd.addr = phys_u32(rxbuf.add(i * 2048)) as u64;
        dd.status = 0;
        i += 1;
    }
    mw(0x2800, phys_u32(rxd as *const u8));
    mw(0x2804, 0);
    mw(0x2808, 32 * 16);
    mw(0x2810, 0);
    mw(0x2818, 31);
    mw(0x0100, 0x0400_801A);

    let txd = core::ptr::addr_of_mut!(E_TXD) as *mut TxD;
    i = 0;
    while i < 8 {
        let dd = &mut *txd.add(i);
        dd.status = 1;
        i += 1;
    }
    mw(0x3800, phys_u32(txd as *const u8));
    mw(0x3804, 0);
    mw(0x3808, 8 * 16);
    mw(0x3810, 0);
    mw(0x3818, 0);
    mw(0x0400, 0x0004_010A);

    let st = mr(0x0008);
    let n = &mut *core::ptr::addr_of_mut!(NIC);
    n.present = true;
    n.kind = KIND_E1000;
    n.name = "Intel 8254x (e1000)";
    n.mac = mac;
    n.link = st & 2 != 0;
    n.arp_ok = false;
    E_TX_TAIL = 0;
    E_RX_TAIL = 0;
    serial_print("[net] e1000 ready");
    true
}

unsafe fn e1000_send(f: &[u8]) -> bool {
    if !info().present || info().kind != KIND_E1000 || f.len() > 2048 {
        return false;
    }
    let mut idx = E_TX_TAIL;
    if mr(0x3818) != idx as u32 {
        /* 固件/外部代理可能推进过 TDT，空环后从 0 重建。 */
        mw(0x3810, 0);
        mw(0x3818, 0);
        idx = 0;
    }
    let txd = core::ptr::addr_of_mut!(E_TXD) as *mut TxD;
    let txb = core::ptr::addr_of_mut!(E_TXB) as *mut u8;
    let buf = txb.add(idx * 2048);
    let len = if f.len() < 60 { 60 } else { f.len() };
    let mut i = 0;
    while i < f.len() {
        *buf.add(i) = f[i];
        i += 1;
    }
    while i < len {
        *buf.add(i) = 0;
        i += 1;
    }
    let dd = &mut *txd.add(idx);
    dd.addr = phys_u32(buf) as u64;
    dd.len = len as u16;
    dd.cso = 0;
    dd.cmd = 0x0B;
    dd.status = 0;
    dd.css = 0;
    mw(0x3818, ((idx + 1) % 8) as u32);
    let mut g = 0;
    while (*txd.add(idx)).status & 1 == 0 && g < 2000 {
        delay_ms(1);
        g += 1;
    }
    E_TX_TAIL = (idx + 1) % 8;
    (*core::ptr::addr_of_mut!(NIC)).tx += 1;
    true
}

unsafe fn e1000_recv(buf: &mut [u8]) -> Option<usize> {
    if !info().present || info().kind != KIND_E1000 {
        return None;
    }
    let rxd = core::ptr::addr_of_mut!(E_RXD) as *mut RxD;
    let idx = E_RX_TAIL;
    let dd = &mut *rxd.add(idx);
    if dd.status & 1 == 0 {
        return None;
    }
    let mut len = dd.len as usize;
    if len > buf.len() {
        len = buf.len();
    }
    let rxb = core::ptr::addr_of_mut!(E_RXB) as *mut u8;
    let src = rxb.add(idx * 2048);
    let mut i = 0;
    while i < len {
        buf[i] = *src.add(i);
        i += 1;
    }
    dd.status = 0;
    mw(0x2818, idx as u32);
    E_RX_TAIL = (idx + 1) % 32;
    (*core::ptr::addr_of_mut!(NIC)).rx += 1;
    Some(len)
}

pub unsafe fn send(frame: &[u8]) -> bool {
    if info().kind == KIND_E1000 {
        e1000_send(frame)
    } else {
        false
    }
}

pub unsafe fn recv(buf: &mut [u8]) -> Option<usize> {
    if info().kind == KIND_E1000 {
        e1000_recv(buf)
    } else {
        None
    }
}

pub unsafe fn refresh_link() {
    if info().kind == KIND_E1000 && !MMIO.is_null() {
        (*core::ptr::addr_of_mut!(NIC)).link = mr(0x0008) & 2 != 0;
    }
}

fn csum(data: &[u8]) -> u16 {
    let mut s = 0u32;
    let mut i = 0;
    while i + 1 < data.len() {
        s += ((data[i] as u32) << 8) | data[i + 1] as u32;
        i += 2;
    }
    if i < data.len() {
        s += (data[i] as u32) << 8;
    }
    while s >> 16 != 0 {
        s = (s & 0xffff) + (s >> 16);
    }
    !(s as u16)
}

fn put16(d: &mut [u8], o: usize, v: u16) {
    d[o] = (v >> 8) as u8;
    d[o + 1] = v as u8;
}

unsafe fn send_arp(tip: [u8; 4]) {
    let mut f = [0u8; 42];
    let mac = info().mac;
    let ip = info().ip;
    let mut i = 0;
    while i < 6 {
        f[i] = 0xff;
        f[6 + i] = mac[i];
        i += 1;
    }
    put16(&mut f, 12, 0x0806);
    put16(&mut f, 14, 1);
    put16(&mut f, 16, 0x0800);
    f[18] = 6;
    f[19] = 4;
    put16(&mut f, 20, 1);
    i = 0;
    while i < 6 {
        f[22 + i] = mac[i];
        f[32 + i] = 0;
        i += 1;
    }
    i = 0;
    while i < 4 {
        f[28 + i] = ip[i];
        f[38 + i] = tip[i];
        i += 1;
    }
    send(&f);
}

unsafe fn send_icmp(tip: [u8; 4]) {
    let mac = info().arp_mac;
    let ip = info().ip;
    let mut f = [0u8; 42 + 16];
    let mut i = 0;
    while i < 6 {
        f[i] = mac[i];
        f[6 + i] = info().mac[i];
        i += 1;
    }
    put16(&mut f, 12, 0x0800);
    f[14] = 0x45;
    f[15] = 0;
    put16(&mut f, 16, 20 + 16);
    put16(&mut f, 18, 0x1234);
    put16(&mut f, 20, 0);
    f[22] = 64;
    f[23] = 1;
    put16(&mut f, 24, 0);
    i = 0;
    while i < 4 {
        f[26 + i] = ip[i];
        f[30 + i] = tip[i];
        i += 1;
    }
    let ipck = csum(&f[14..34]);
    put16(&mut f, 24, ipck);
    let o = 34;
    f[o] = 8;
    f[o + 1] = 0;
    put16(&mut f, o + 2, 0);
    put16(&mut f, o + 4, 0x0001);
    put16(&mut f, o + 6, 0x0001);
    let mut k = 0;
    while k < 8 {
        f[o + 8 + k] = k as u8 + 0x30;
        k += 1;
    }
    let ck = csum(&f[o..o + 16]);
    put16(&mut f, o + 2, ck);
    send(&f);
}

static mut PING_OK: bool = false;

unsafe fn handle_frame(f: &[u8]) {
    if f.len() < 14 {
        return;
    }
    let et = ((f[12] as u16) << 8) | f[13] as u16;
    if et == 0x0806 && f.len() >= 42 {
        let op = ((f[20] as u16) << 8) | f[21] as u16;
        if op == 2 {
            let n = &mut *core::ptr::addr_of_mut!(NIC);
            let mut i = 0;
            while i < 6 {
                n.arp_mac[i] = f[22 + i];
                i += 1;
            }
            n.arp_ok = true;
        }
    } else if et == 0x0800 && f.len() >= 42 {
        let ihl = (f[14] & 0x0f) as usize * 4;
        let proto = f[23];
        if proto == 1 && f.len() >= 14 + ihl + 8 {
            let t = f[14 + ihl];
            if t == 0 {
                PING_OK = true;
            }
        }
    }
}

pub unsafe fn poll_once() {
    let mut buf = [0u8; 1600];
    let mut g = 0;
    while g < 8 {
        match recv(&mut buf) {
            Some(n) => handle_frame(&buf[..n]),
            None => break,
        }
        g += 1;
    }
}

pub unsafe fn ping(tip: [u8; 4], timeout_ms: u32) -> bool {
    if !info().present {
        return false;
    }
    let n = &mut *core::ptr::addr_of_mut!(NIC);
    n.arp_ok = false;
    PING_OK = false;
    send_arp(tip);
    let mut t = 0u32;
    while t < 600 && !(*core::ptr::addr_of!(NIC)).arp_ok {
        poll_once();
        delay_ms(1);
        t += 1;
    }
    if !(*core::ptr::addr_of!(NIC)).arp_ok {
        return false;
    }
    send_icmp(tip);
    t = 0;
    while t < timeout_ms {
        poll_once();
        if PING_OK {
            return true;
        }
        delay_ms(1);
        t += 1;
    }
    false
}

pub fn parse_ip(s: &str) -> Option<[u8; 4]> {
    let b = s.as_bytes();
    let mut out = [0u8; 4];
    let mut part = 0usize;
    let mut val = 0u32;
    let mut any = false;
    for c in b.iter() {
        if *c >= b'0' && *c <= b'9' {
            val = val * 10 + (*c - b'0') as u32;
            if val > 255 {
                return None;
            }
            any = true;
        } else if *c == b'.' {
            if part >= 3 || !any {
                return None;
            }
            out[part] = val as u8;
            part += 1;
            val = 0;
            any = false;
        } else {
            return None;
        }
    }
    if part != 3 || !any {
        return None;
    }
    out[3] = val as u8;
    Some(out)
}

pub unsafe fn fmt_mac(out: &mut [u8]) -> usize {
    let m = info().mac;
    let mut l = 0usize;
    let mut i = 0;
    while i < 6 {
        let hi = m[i] >> 4;
        let lo = m[i] & 0xf;
        if l < out.len() {
            out[l] = if hi < 10 { b'0' + hi } else { b'a' + hi - 10 };
            l += 1;
        }
        if l < out.len() {
            out[l] = if lo < 10 { b'0' + lo } else { b'a' + lo - 10 };
            l += 1;
        }
        if i < 5 && l < out.len() {
            out[l] = b':';
            l += 1;
        }
        i += 1;
    }
    l
}

pub unsafe fn fmt_ip(out: &mut [u8], ip: [u8; 4]) -> usize {
    let mut l = 0usize;
    let mut i = 0;
    while i < 4 {
        l += crate::hw::num2(&mut out[l..], ip[i] as u32, 1);
        if i < 3 && l < out.len() {
            out[l] = b'.';
            l += 1;
        }
        i += 1;
    }
    l
}