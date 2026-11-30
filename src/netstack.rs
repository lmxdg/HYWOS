#![allow(dead_code)]

//! HYWOS IPv4 网络栈（1.3.0）：ARP / DHCP / DNS / TCP / HTTP。
//!
//! 传输层实现 TCP 客户端与明文 HTTP；HTTPS 由 BearSSL TLS 1.2 通道完成。

use crate::efi::{bs_stall, serial_print};
use crate::net;

pub struct Cfg {
    pub ip: [u8; 4],
    pub mask: [u8; 4],
    pub gw: [u8; 4],
    pub dns: [u8; 4],
    pub dhcp: bool,
    pub ready: bool,
    pub tried: bool,
}

static mut CFG: Cfg = Cfg {
    ip: [0, 0, 0, 0],
    mask: [0, 0, 0, 0],
    gw: [0, 0, 0, 0],
    dns: [0, 0, 0, 0],
    dhcp: false,
    ready: false,
    tried: false,
};

pub fn cfg() -> &'static Cfg {
    unsafe { &*core::ptr::addr_of!(CFG) }
}

pub fn has_lease() -> bool {
    cfg().dhcp && cfg().ready
}

#[derive(Clone, Copy)]
struct ArpEnt {
    ip: [u8; 4],
    mac: [u8; 6],
    ok: bool,
}

static mut ARP: [ArpEnt; 8] = [ArpEnt { ip: [0; 4], mac: [0; 6], ok: false }; 8];
static mut ARP_N: usize = 0;

static mut XID: u32 = 0x4859_4f53;
static mut IP_ID: u16 = 1;

fn put16(d: &mut [u8], o: usize, v: u16) {
    d[o] = (v >> 8) as u8;
    d[o + 1] = v as u8;
}

fn get16(d: &[u8], o: usize) -> u16 {
    ((d[o] as u16) << 8) | d[o + 1] as u16
}

fn put32(d: &mut [u8], o: usize, v: u32) {
    d[o] = (v >> 24) as u8;
    d[o + 1] = (v >> 16) as u8;
    d[o + 2] = (v >> 8) as u8;
    d[o + 3] = v as u8;
}

fn get32(d: &[u8], o: usize) -> u32 {
    ((d[o] as u32) << 24) | ((d[o + 1] as u32) << 16) | ((d[o + 2] as u32) << 8) | d[o + 3] as u32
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

unsafe fn send_frame(dst: [u8; 6], et: u16, payload: &[u8]) -> bool {
    let mac = net::info().mac;
    let mut f = [0u8; 1600];
    let mut i = 0;
    while i < 6 {
        f[i] = dst[i];
        f[6 + i] = mac[i];
        i += 1;
    }
    put16(&mut f, 12, et);
    let n = if payload.len() > 1580 { 1580 } else { payload.len() };
    i = 0;
    while i < n {
        f[14 + i] = payload[i];
        i += 1;
    }
    net::send(&f[..14 + n])
}

unsafe fn arp_find(ip: [u8; 4]) -> Option<[u8; 6]> {
    let a = &*core::ptr::addr_of!(ARP);
    let mut i = 0;
    while i < ARP_N {
        if a[i].ok && a[i].ip == ip {
            return Some(a[i].mac);
        }
        i += 1;
    }
    None
}

unsafe fn arp_add(ip: [u8; 4], mac: [u8; 6]) {
    let a = &mut *core::ptr::addr_of_mut!(ARP);
    let mut i = 0;
    while i < ARP_N {
        if a[i].ip == ip {
            a[i].mac = mac;
            a[i].ok = true;
            return;
        }
        i += 1;
    }
    if ARP_N < 8 {
        a[ARP_N].ip = ip;
        a[ARP_N].mac = mac;
        a[ARP_N].ok = true;
        ARP_N += 1;
    } else {
        a[0].ip = ip;
        a[0].mac = mac;
        a[0].ok = true;
    }
}

unsafe fn send_arp_req(tip: [u8; 4]) {
    let mac = net::info().mac;
    let ip = cfg().ip;
    let mut f = [0u8; 42];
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
    net::send(&f);
}

unsafe fn next_ip(buf: &mut [u8]) -> Option<usize> {
    let mut tmp = [0u8; 1600];
    let mut g = 0;
    while g < 16 {
        match net::recv(&mut tmp) {
            Some(n) => {
                if n >= 42 && get16(&tmp, 12) == 0x0806 && get16(&tmp, 20) == 2 {
                    let mut ip = [0u8; 4];
                    let mut mac = [0u8; 6];
                    let mut i = 0;
                    while i < 4 {
                        ip[i] = tmp[28 + i];
                        i += 1;
                    }
                    i = 0;
                    while i < 6 {
                        mac[i] = tmp[22 + i];
                        i += 1;
                    }
                    arp_add(ip, mac);
                } else if n >= 34 && get16(&tmp, 12) == 0x0800 {
                    if tmp[23] == 6 {
                        let ihl0 = (tmp[14] & 0x0f) as usize * 4;
                        if n >= 14 + ihl0 + 20 {
                            let sp0 = get16(&tmp, 14 + ihl0);
                            let dp0 = get16(&tmp, 14 + ihl0 + 2);
                            let ts = &*core::ptr::addr_of!(TCP);
if TCP_STATE() == 2 && dp0 == ts.sport && sp0 == ts.dport {
                                let hl0 = ((tmp[14 + ihl0 + 12] >> 4) & 0x0f) as usize * 4;
                                let tot0 = get16(&tmp, 16) as usize;
                                let dlen0 = tot0.saturating_sub(ihl0 + hl0).min(n - 14 - ihl0 - hl0);
                                let payload = &tmp[14..];
                                tcp_rx_push(payload, ihl0 + hl0, dlen0);
                            }
                        }
                    }
                    let mut sip = [0u8; 4];
                    let mut smac = [0u8; 6];
                    let mut q = 0;
                    while q < 4 { sip[q] = tmp[26 + q]; q += 1; }
                    q = 0;
                    while q < 6 { smac[q] = tmp[6 + q]; q += 1; }
                    if sip != [0; 4] { arp_add(sip, smac); }
                    let ihl = (tmp[14] & 0x0f) as usize * 4;
                    let tot = get16(&tmp, 16) as usize;
                    if ihl >= 20 && tot >= ihl && 14 + tot <= n {
                        let l = tot;
                        if l <= buf.len() {
                            let mut k = 0;
                            while k < l {
                                buf[k] = tmp[14 + k];
                                k += 1;
                            }
                            return Some(l);
                        }
                    }
                }
            }
            None => break,
        }
        g += 1;
    }
    None
}

unsafe fn arp_resolve(ip: [u8; 4], ms: u32) -> Option<[u8; 6]> {
    if let Some(m) = arp_find(ip) {
        return Some(m);
    }
    send_arp_req(ip);
    let mut t = 0u32;
    while t < ms {
        let mut b = [0u8; 1600];
        let _ = next_ip(&mut b);
        if let Some(m) = arp_find(ip) {
            return Some(m);
        }
        bs_stall(1000);
        t += 1;
    }
    None
}

unsafe fn ip_build(src: [u8; 4], dst: [u8; 4], proto: u8, payload: &[u8], out: &mut [u8]) -> usize {
    let tot = 20 + payload.len();
    out[0] = 0x45;
    out[1] = 0;
    put16(out, 2, tot as u16);
    IP_ID = IP_ID.wrapping_add(1);
    put16(out, 4, IP_ID);
    put16(out, 6, 0);
    out[8] = 64;
    out[9] = proto;
    put16(out, 10, 0);
    let mut i = 0;
    while i < 4 {
        out[12 + i] = src[i];
        out[16 + i] = dst[i];
        i += 1;
    }
    put16(out, 10, csum(&out[..20]));
    i = 0;
    while i < payload.len() {
        out[20 + i] = payload[i];
        i += 1;
    }
    tot
}

unsafe fn send_ip(dst: [u8; 4], proto: u8, payload: &[u8]) -> bool {
    let c = cfg();
    let broadcast = dst == [255, 255, 255, 255];
    let nexthop = if broadcast || dst[..3] == c.ip[..3] { dst } else { c.gw };
    let mac = if broadcast {
        [0xff; 6]
    } else {
        match arp_resolve(nexthop, 800) {
            Some(m) => m,
            None => return false,
        }
    };
    let mut ip = [0u8; 1600];
    let n = ip_build(c.ip, dst, proto, payload, &mut ip);
    send_frame(mac, 0x0800, &ip[..n])
}

unsafe fn udp_send(dst: [u8; 4], sport: u16, dport: u16, data: &[u8]) -> bool {
    let mut u = [0u8; 1500];
    let ulen = 8 + data.len();
    put16(&mut u, 0, sport);
    put16(&mut u, 2, dport);
    put16(&mut u, 4, ulen as u16);
    put16(&mut u, 6, 0);
    let mut i = 0;
    while i < data.len() {
        u[8 + i] = data[i];
        i += 1;
    }
    let c = cfg();
    let mut ph = [0u8; 12];
    i = 0;
    while i < 4 {
        ph[i] = c.ip[i];
        ph[4 + i] = dst[i];
        i += 1;
    }
    ph[8] = 0;
    ph[9] = 17;
    put16(&mut ph, 10, ulen as u16);
    let mut sum = 0u32;
    let mut k = 0;
    while k < 12 {
        sum += get16(&ph, k) as u32;
        k += 2;
    }
    let mut j = 0;
    while j + 1 < ulen {
        sum += get16(&u, j) as u32;
        j += 2;
    }
    if j < ulen {
        sum += (u[j] as u32) << 8;
    }
    while sum >> 16 != 0 {
        sum = (sum & 0xffff) + (sum >> 16);
    }
    let ck = !(sum as u16);
    put16(&mut u, 6, if ck == 0 { 0xffff } else { ck });
    send_ip(dst, 17, &u[..ulen])
}

struct UdpPkt {
    src: [u8; 4],
    sport: u16,
    dport: u16,
    off: usize,
}

unsafe fn parse_udp(ip: &[u8]) -> Option<UdpPkt> {
    if ip.len() < 28 || ip[9] != 17 {
        return None;
    }
    let ihl = (ip[0] & 0x0f) as usize * 4;
    if ip.len() < ihl + 8 {
        return None;
    }
    let ulen = get16(ip, ihl + 4) as usize;
    if ihl + ulen > ip.len() {
        return None;
    }
    let mut src = [0u8; 4];
    let mut i = 0;
    while i < 4 {
        src[i] = ip[12 + i];
        i += 1;
    }
    Some(UdpPkt {
        src,
        sport: get16(ip, ihl),
        dport: get16(ip, ihl + 2),
        off: ihl + 8,
    })
}

unsafe fn dhcp_try() -> bool {
    let mac = net::info().mac;
    XID = XID.wrapping_add(0x1234_5678);
    let xid = XID;
    let mut p = [0u8; 300];
    p[0] = 1;
    p[1] = 1;
    p[2] = 6;
    p[3] = 0;
    put32(&mut p, 4, xid);
    put16(&mut p, 8, 0);
    put16(&mut p, 10, 0x8000);
    let mut i = 0;
    while i < 6 {
        p[28 + i] = mac[i];
        i += 1;
    }
    put32(&mut p, 236, 0x6382_5363);
    let mut o = 240;
    p[o] = 53;
    p[o + 1] = 1;
    p[o + 2] = 1;
    o += 3;
    p[o] = 55;
    p[o + 1] = 3;
    p[o + 2] = 1;
    p[o + 3] = 3;
    p[o + 4] = 6;
    o += 5;
    p[o] = 255;
    o += 1;
    let mut u = [0u8; 320];
    put16(&mut u, 0, 68);
    put16(&mut u, 2, 67);
    put16(&mut u, 4, (8 + o) as u16);
    let mut k = 0;
    while k < o {
        u[8 + k] = p[k];
        k += 1;
    }
    put16(&mut u, 6, 0);
    let mut ip = [0u8; 400];
    let n = ip_build([0; 4], [255, 255, 255, 255], 17, &u[..8 + o], &mut ip);
    send_frame([0xff; 6], 0x0800, &ip[..n]);

    let mut stage = 0u8;
    let mut offered = [0u8; 4];
    let mut mask = [255, 255, 255, 0];
    let mut gw = [0u8; 4];
    let mut dns = [0u8; 4];
    let mut server = [0u8; 4];
    let mut t = 0u32;
    while t < 2400 {
        let mut b = [0u8; 1600];
        if let Some(n) = next_ip(&mut b) {
            if let Some(u) = parse_udp(&b[..n]) {
                if u.sport == 67 && u.dport == 68 && n >= u.off + 240 {
                    let bp = u.off;
                    if b[bp] == 2 && get32(&b, bp + 4) == xid {
                        offered.copy_from_slice(&b[bp + 16..bp + 20]);
                        let mut q = bp + 240;
                        let mut typ = 0u8;
                        while q + 1 < n && b[q] != 255 {
                            let code = b[q];
                            let len = b[q + 1] as usize;
                            if code == 53 && len == 1 {
                                typ = b[q + 2];
                            }
                            if code == 1 && len == 4 {
                                mask.copy_from_slice(&b[q + 2..q + 6]);
                            }
                            if code == 3 && len >= 4 {
                                gw.copy_from_slice(&b[q + 2..q + 6]);
                            }
                            if code == 6 && len >= 4 {
                                dns.copy_from_slice(&b[q + 2..q + 6]);
                            }
                            if code == 54 && len == 4 {
                                server.copy_from_slice(&b[q + 2..q + 6]);
                            }
                            q += 2 + len;
                        }
                        if stage == 0 && typ == 2 {
                            stage = 1;
                            let mut r = [0u8; 300];
                            r[0] = 1;
                            r[1] = 1;
                            r[2] = 6;
                            r[3] = 0;
                            put32(&mut r, 4, xid);
                            put16(&mut r, 10, 0x8000);
                            i = 0;
                            while i < 6 {
                                r[28 + i] = mac[i];
                                i += 1;
                            }
                            put32(&mut r, 236, 0x6382_5363);
                            let mut oo = 240;
                            r[oo] = 53;
                            r[oo + 1] = 1;
                            r[oo + 2] = 3;
                            oo += 3;
                            r[oo] = 50;
                            r[oo + 1] = 4;
                            i = 0;
                            while i < 4 {
                                r[oo + 2 + i] = offered[i];
                                i += 1;
                            }
                            oo += 6;
                            r[oo] = 54;
                            r[oo + 1] = 4;
                            i = 0;
                            while i < 4 {
                                r[oo + 2 + i] = server[i];
                                i += 1;
                            }
                            oo += 6;
                            r[oo] = 255;
                            oo += 1;
                            let mut uu = [0u8; 320];
                            put16(&mut uu, 0, 68);
                            put16(&mut uu, 2, 67);
                            put16(&mut uu, 4, (8 + oo) as u16);
                            k = 0;
                            while k < oo {
                                uu[8 + k] = r[k];
                                k += 1;
                            }
                            let mut ip2 = [0u8; 400];
                            let nn = ip_build([0; 4], [255, 255, 255, 255], 17, &uu[..8 + oo], &mut ip2);
                            send_frame([0xff; 6], 0x0800, &ip2[..nn]);
                        } else if stage == 1 && typ == 5 {
                            let c = &mut *core::ptr::addr_of_mut!(CFG);
                            c.ip = offered;
                            c.mask = mask;
                            c.gw = if gw == [0; 4] { [10, 0, 2, 2] } else { gw };
                            c.dns = if dns == [0; 4] { c.gw } else { dns };
                            c.dhcp = true;
                            c.ready = true;
                            net::set_ip(c.ip, c.gw);
                            serial_print("[net] DHCP lease acquired");
                            return true;
                        }
                    }
                }
            }
        }
        bs_stall(1000);
        t += 1;
    }
    serial_print("[net] DHCP timeout");
    false
}

pub unsafe fn ensure() -> bool {
    let c = &mut *core::ptr::addr_of_mut!(CFG);
    if c.ready {
        return true;
    }
    if !net::info().present {
        return false;
    }
    if !c.tried {
        c.tried = true;
        if dhcp_try() {
            return true;
        }
    }
    false
}

pub unsafe fn dhcp() -> bool {
    let c = &mut *core::ptr::addr_of_mut!(CFG);
    c.ready = false;
    c.tried = false;
    c.dhcp = false;
    c.ip = [0; 4];
    c.mask = [0; 4];
    c.gw = [0; 4];
    c.dns = [0; 4];
    net::set_ip([0; 4], [0; 4]);
    ARP_N = 0;
    if dhcp_try() {
        return true;
    }
    /* QEMU/真实网卡偶发丢首个 DISCOVER：再试一次。 */
    ARP_N = 0;
    dhcp_try()
}

pub unsafe fn dns_resolve(name: &str) -> Option<[u8; 4]> {
    if let Some(ip) = net::parse_ip(name) {
        return Some(ip);
    }
    ensure();
    let c = cfg();
    if c.dns == [0; 4] {
        return None;
    }
    let mut q = [0u8; 256];
    let id = (XID & 0xffff) as u16 | 0x0100;
    put16(&mut q, 0, id);
    put16(&mut q, 2, 0x0100);
    put16(&mut q, 4, 1);
    put16(&mut q, 6, 0);
    put16(&mut q, 8, 0);
    put16(&mut q, 10, 0);
    let mut o = 12;
    let b = name.as_bytes();
    let mut start = 0;
    let mut i = 0;
    while i <= b.len() {
        if i == b.len() || b[i] == b'.' {
            let l = i - start;
            if l == 0 || l > 63 {
                return None;
            }
            q[o] = l as u8;
            o += 1;
            let mut k = 0;
            while k < l {
                q[o] = b[start + k];
                o += 1;
                k += 1;
            }
            start = i + 1;
        }
        i += 1;
    }
    q[o] = 0;
    o += 1;
    put16(&mut q, o, 1);
    o += 2;
    put16(&mut q, o, 1);
    o += 2;
    let mut dns_try = 0u32;
    while dns_try < 2 {
    let _ = udp_send(c.dns, 49153, 53, &q[..o]);
    let mut t = 0u32;
    while t < 1500 {
        let mut b2 = [0u8; 1600];
        if let Some(n) = next_ip(&mut b2) {
            if let Some(u) = parse_udp(&b2[..n]) {
                if u.sport == 53 && u.dport == 49153 && n >= u.off + 12 {
                    let p = &b2[u.off..n];
                    if get16(p, 0) == id {
                        let an = get16(p, 6) as usize;
                        let mut off = 12;
                        while off < p.len() && p[off] != 0 {
                            off += 1 + p[off] as usize;
                        }
                        off += 5;
                        let mut a = 0;
                        while a < an && off + 12 <= p.len() {
                            if p[off] & 0xc0 == 0xc0 {
                                off += 2;
                            } else {
                                while off < p.len() && p[off] != 0 {
                                    off += 1 + p[off] as usize;
                                }
                                off += 1;
                            }
                            if off + 10 > p.len() {
                                break;
                            }
                            let typ = get16(p, off);
                            let rdlen = get16(p, off + 8) as usize;
                            off += 10;
                            if typ == 1 && rdlen == 4 && off + 4 <= p.len() {
                                let mut ip = [0u8; 4];
                                ip.copy_from_slice(&p[off..off + 4]);
                                serial_print("[net] DNS answer");
                                return Some(ip);
                            }
                            off += rdlen;
                            a += 1;
                        }
                    }
                }
            }
        }
        bs_stall(1000);
        t += 1;
    }
    dns_try += 1;
    }
    serial_print("[net] DNS timeout");
    None
}
/* ---------------- TCP / HTTP 客户端 ---------------- */

static mut SPORT: u16 = 49152;

struct Tcb {
    ip: [u8; 4],
    mac: [u8; 6],
    sport: u16,
    dport: u16,
    snd_nxt: u32,
    snd_una: u32,
    rcv_nxt: u32,
    state: u8,
}

static mut TCP: Tcb = Tcb {
    ip: [0; 4],
    mac: [0; 6],
    sport: 0,
    dport: 0,
    snd_nxt: 0,
    snd_una: 0,
    rcv_nxt: 0,
    state: 0,
};

static mut HTTPBUF: [u8; 16384] = [0; 16384];
static mut TCPRX: [u8; 16384] = [0; 16384];
static mut TCPRX_LEN: usize = 0;
static mut TCPRX_OFF: usize = 0;

#[inline]
unsafe fn TCP_STATE() -> u32 {
    let t = &*core::ptr::addr_of!(TCP);
    t.state as u32
}

unsafe fn tcp_rx_push(ip: &[u8], payload_off: usize, dlen: usize) {
    if dlen == 0 { return; }
    let t = &mut *core::ptr::addr_of_mut!(TCP);
    let dst = &mut *core::ptr::addr_of_mut!(TCPRX);
    if TCPRX_LEN + dlen > dst.len() { return; }
    let mut i = 0usize;
    while i < dlen {
        dst[TCPRX_LEN + i] = ip[payload_off + i];
        i += 1;
    }
    TCPRX_LEN += dlen;
    t.rcv_nxt = t.rcv_nxt.wrapping_add(dlen as u32);
    let _ = tcp_build(t.ip, t.mac, t.sport, t.dport, t.snd_nxt, t.rcv_nxt, 0x10, &[]);
}

pub fn parse_url(url: &str) -> Option<(&str, &str, u16)> {
    let b = url.as_bytes();
    if b.len() < 8 || !url.starts_with("http://") {
        return None;
    }
    let rest = &url[7..];
    let rb = rest.as_bytes();
    let mut host_end = rest.len();
    let mut path_start = rest.len();
    let mut i = 0;
    while i < rb.len() {
        if rb[i] == b'/' {
            host_end = i;
            path_start = i;
            break;
        }
        i += 1;
    }
    let host = &rest[..host_end];
    let path = if path_start < rest.len() { &rest[path_start..] } else { "/" };
    let mut port = 80u16;
    let mut h = host;
    let mut j = 0;
    while j < host.len() {
        if host.as_bytes()[j] == b':' {
            h = &host[..j];
            let mut p = 0u16;
            let mut k = j + 1;
            while k < host.len() {
                let c = host.as_bytes()[k];
                if c < b'0' || c > b'9' {
                    return None;
                }
                p = p * 10 + (c - b'0') as u16;
                k += 1;
            }
            port = p;
            break;
        }
        j += 1;
    }
    if h.is_empty() {
        return None;
    }
    Some((h, path, port))
}

unsafe fn tcp_build(dst: [u8; 4], mac: [u8; 6], sport: u16, dport: u16, seq: u32, ack: u32, flags: u8, data: &[u8]) -> bool {
    let mut seg = [0u8; 1460];
    let hl = if flags & 0x02 != 0 { 24 } else { 20 };
    put16(&mut seg, 0, sport);
    put16(&mut seg, 2, dport);
    put32(&mut seg, 4, seq);
    put32(&mut seg, 8, ack);
    seg[12] = ((hl / 4) as u8) << 4;
    seg[13] = flags;
    put16(&mut seg, 14, 64240);
    put16(&mut seg, 16, 0);
    put16(&mut seg, 18, 0);
    let mut o = 20;
    if hl == 24 {
        seg[20] = 2;
        seg[21] = 4;
        put16(&mut seg, 22, 1460);
        o = 24;
    }
    if data.len() > seg.len() - o {
        return false;
    }
    let mut i = 0;
    while i < data.len() {
        seg[o + i] = data[i];
        i += 1;
    }
    let seglen = o + data.len();
    let c = cfg();
    let mut ph = [0u8; 12];
    i = 0;
    while i < 4 {
        ph[i] = c.ip[i];
        ph[4 + i] = dst[i];
        i += 1;
    }
    ph[8] = 0;
    ph[9] = 6;
    put16(&mut ph, 10, seglen as u16);
    let mut sum = 0u32;
    let mut k = 0;
    while k < 12 {
        sum += get16(&ph, k) as u32;
        k += 2;
    }
    let mut j = 0;
    while j + 1 < seglen {
        sum += get16(&seg, j) as u32;
        j += 2;
    }
    if j < seglen {
        sum += (seg[j] as u32) << 8;
    }
    while sum >> 16 != 0 {
        sum = (sum & 0xffff) + (sum >> 16);
    }
    let ck = !(sum as u16);
    put16(&mut seg, 16, if ck == 0 { 0xffff } else { ck });
    let mut ip = [0u8; 1500];
    let n = ip_build(c.ip, dst, 6, &seg[..seglen], &mut ip);
    send_frame(mac, 0x0800, &ip[..n])
}

unsafe fn tcp_connect(ip: [u8; 4], port: u16) -> bool {
    if !ensure() {
        return false;
    }
    let c = cfg();
    let same = ip[0] == c.ip[0] && ip[1] == c.ip[1] && ip[2] == c.ip[2];
    let nexthop = if same { ip } else { c.gw };
    let mac = match arp_resolve(nexthop, 900) {
        Some(m) => m,
        None => return false,
    };
    let sport = SPORT;
    SPORT = SPORT.wrapping_add(1);
    if SPORT < 49152 {
        SPORT = 49152;
    }
    let t = &mut *core::ptr::addr_of_mut!(TCP);
    t.ip = ip;
    t.mac = mac;
    t.sport = sport;
    t.dport = port;
    t.snd_nxt = 0x2000_0000u32.wrapping_add((sport as u32) << 8);
    t.snd_una = t.snd_nxt;
    t.rcv_nxt = 0;
    t.state = 1;
    let mut attempt = 0u32;
    while attempt < 2 {
        if !tcp_build(ip, mac, sport, port, t.snd_nxt, 0, 0x02, &[]) {
            return false;
        }
        t.snd_nxt = t.snd_nxt.wrapping_add(1);
        let mut ms = 0u32;
        while ms < 1800 {
            let mut b = [0u8; 1600];
            if let Some(n) = next_ip(&mut b) {
                if n >= 34 && b[9] == 6 {
                    let ihl = (b[0] & 0x0f) as usize * 4;
                    if n >= ihl + 20 {
                        let sp = get16(&b, ihl);
                        let dp = get16(&b, ihl + 2);
                        if dp == sport && sp == port {
                            let seq = get32(&b, ihl + 4);
                            let ack = get32(&b, ihl + 8);
                            let flags = b[ihl + 13];
                            if flags & 0x12 == 0x12 && ack == t.snd_nxt {
                                t.rcv_nxt = seq.wrapping_add(1);
                                t.snd_una = ack;
                                t.state = 2;
                                let _ = tcp_build(ip, mac, sport, port, t.snd_nxt, t.rcv_nxt, 0x10, &[]);
                                return true;
                            }
                            if flags & 0x04 != 0 {
                                t.state = 0;
                                return false;
                            }
                        }
                    }
                }
            }
            bs_stall(1000);
            ms += 1;
        }
        /* SYN 丢失：重传。 */
        t.snd_nxt = t.snd_nxt.wrapping_sub(1);
        attempt += 1;
    }
    t.state = 0;
    false
}

unsafe fn tcp_send_data(data: &[u8]) -> bool {
    let t = &mut *core::ptr::addr_of_mut!(TCP);
    if t.state != 2 {
        return false;
    }
    if !tcp_build(t.ip, t.mac, t.sport, t.dport, t.snd_nxt, t.rcv_nxt, 0x18, data) {
        return false;
    }
    t.snd_nxt = t.snd_nxt.wrapping_add(data.len() as u32);
    let mut ms = 0u32;
    while ms < 1000 {
        let mut b = [0u8; 1600];
        if let Some(n) = next_ip(&mut b) {
            if n >= 34 && b[9] == 6 {
                let ihl = (b[0] & 0x0f) as usize * 4;
                if n >= ihl + 20 && get16(&b, ihl + 2) == t.sport {
                    let ack = get32(&b, ihl + 8);
                    if ack.wrapping_sub(t.snd_una) > 0 && ack.wrapping_sub(t.snd_nxt) <= 0 {
                        t.snd_una = ack;
                        return true;
                    }
                }
            }
        }
        bs_stall(1000);
        ms += 1;
    }
    false
}

unsafe fn tcp_recv(out: &mut [u8], timeout_ms: u32) -> Option<usize> {
    let mut got = 0usize;
    let mut ms = 0u32;
    loop {
        let t = &mut *core::ptr::addr_of_mut!(TCP);
        if TCPRX_OFF < TCPRX_LEN && got < out.len() {
            let q = &*core::ptr::addr_of!(TCPRX);
            let avail = TCPRX_LEN - TCPRX_OFF;
            let take = if avail < out.len() - got { avail } else { out.len() - got };
            let mut i = 0usize;
            while i < take {
                out[got + i] = q[TCPRX_OFF + i];
                i += 1;
            }
            TCPRX_OFF += take;
            got += take;
        }
        if got >= out.len() {
            return Some(got);
        }
        if TCPRX_OFF >= TCPRX_LEN && got > 0 {
            return Some(got);
        }
        if ms >= timeout_ms {
            if got > 0 { return Some(got); }
            if t.state == 0 { return None; }
            return None;
        }
        let mut b = [0u8; 1600];
        let mut got_frame = false;
        if let Some(n) = next_ip(&mut b) {
            got_frame = true;
            if n >= 34 && b[9] == 6 {
                let ihl = (b[0] & 0x0f) as usize * 4;
                if n >= ihl + 20 {
                    let sp = get16(&b, ihl);
                    let dp = get16(&b, ihl + 2);
                    if dp == t.sport && sp == t.dport {
                        let ack = get32(&b, ihl + 8);
                        let flags = b[ihl + 13];
                        if flags & 0x10 != 0 {
                            t.snd_una = ack;
                        }
                        if flags & 0x01 != 0 {
                            t.rcv_nxt = t.rcv_nxt.wrapping_add(1);
                            let _ = tcp_build(t.ip, t.mac, t.sport, t.dport, t.snd_nxt, t.rcv_nxt, 0x10, &[]);
                            t.state = 0;
                            if got > 0 { return Some(got); }
                            return None;
                        }
                    }
                }
            }
        }
        if !got_frame {
            bs_stall(1000);
        }
        ms += 1;
    }
}

/* ---------------- TLS/HTTPS 桥接（供 BearSSL 调用） ---------------- */

#[no_mangle]
pub unsafe extern "efiapi" fn hyw_tcp_connect(ip: *const u8, port: u32) -> i32 {
    if ip.is_null() {
        return 0;
    }
    let mut a = [0u8; 4];
    let mut i = 0;
    while i < 4 {
        a[i] = *ip.add(i);
        i += 1;
    }
    TCPRX_LEN = 0;
    TCPRX_OFF = 0;
    if tcp_connect(a, port as u16) { 1 } else { 0 }
}

#[no_mangle]
pub unsafe extern "efiapi" fn hyw_tcp_write(buf: *const u8, len: u32) -> i32 {
    if buf.is_null() || len == 0 {
        return 0;
    }
    let data = core::slice::from_raw_parts(buf, len as usize);
    let mut off = 0usize;
    while off < data.len() {
        let end = if off + 1200 < data.len() { off + 1200 } else { data.len() };
        if !tcp_send_data(&data[off..end]) {
            return -1;
        }
        off = end;
    }
    len as i32
}

#[no_mangle]
pub unsafe extern "efiapi" fn hyw_tcp_read(buf: *mut u8, len: u32) -> i32 {
    if buf.is_null() || len == 0 {
        return -1;
    }
    let out = core::slice::from_raw_parts_mut(buf, len as usize);
    match tcp_recv(out, 5000) {
        Some(n) if n > 0 => n as i32,
        _ => {
            let t = &*core::ptr::addr_of!(TCP);
            if t.state == 0 { -1 } else { 0 }
        }
    }
}

#[no_mangle]
pub unsafe extern "efiapi" fn hyw_tcp_close() {
    TCPRX_LEN = 0;
    TCPRX_OFF = 0;
    let t = &mut *core::ptr::addr_of_mut!(TCP);
    if t.state == 2 {
        let _ = tcp_build(t.ip, t.mac, t.sport, t.dport, t.snd_nxt, t.rcv_nxt, 0x11, &[]);
        t.snd_nxt = t.snd_nxt.wrapping_add(1);
        t.state = 0;
    }
}

fn days_from_civil(y: i32, m: i32, d: i32) -> i64 {
    let y = y - if m <= 2 { 1 } else { 0 };
    let era = if y >= 0 { y } else { y - 399 } / 400;
    let yoe = y - era * 400;
    let mp = m + if m > 2 { -3 } else { 9 };
    let doy = (153 * mp + 2) / 5 + d - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    (era as i64) * 146097 + doe as i64 - 719468
}

fn epoch_time() -> (u32, u32) {
    unsafe {
        if let Some(t) = crate::hw::get_time() {
            let days = days_from_civil(t.year as i32, t.month as i32, t.day as i32);
            if days > 0 {
                return ((days + 719528) as u32, (t.hour as u32) * 3600 + (t.minute as u32) * 60 + t.second as u32);
            }
        }
    }
    /* 2026-01-01 fallback */
    ((days_from_civil(2026, 1, 1) + 719528) as u32, 0)
}

fn parse_https(url: &str) -> Option<(&str, &str, u16)> {
    if !url.starts_with("https://") {
        return None;
    }
    let rest = &url[8..];
    let rb = rest.as_bytes();
    let mut host_end = rest.len();
    let mut path_start = rest.len();
    let mut i = 0;
    while i < rb.len() {
        if rb[i] == b'/' {
            host_end = i;
            path_start = i;
            break;
        }
        i += 1;
    }
    let host = &rest[..host_end];
    let path = if path_start < rest.len() { &rest[path_start..] } else { "/" };
    let mut port = 443u16;
    let mut h = host;
    let mut j = 0;
    while j < host.len() {
        if host.as_bytes()[j] == b':' {
            h = &host[..j];
            let mut p = 0u16;
            let mut k = j + 1;
            while k < host.len() {
                let c = host.as_bytes()[k];
                if c < b'0' || c > b'9' { return None; }
                p = p * 10 + (c - b'0') as u16;
                k += 1;
            }
            port = p;
            break;
        }
        j += 1;
    }
    if h.is_empty() { None } else { Some((h, path, port)) }
}

extern "efiapi" {
    fn hyw_tls_https_get(
        host: *const u8,
        host_len: u32,
        ip: *const u8,
        port: u32,
        path: *const u8,
        path_len: u32,
        out: *mut u8,
        out_cap: u32,
        err: *mut u32,
        days: u32,
        secs: u32,
        redirect: *mut u8,
        redirect_cap: u32,
        redirect_len: *mut u32,
    ) -> i32;
    fn hyw_tls_https_post(
        host: *const u8,
        host_len: u32,
        ip: *const u8,
        port: u32,
        path: *const u8,
        path_len: u32,
        auth: *const u8,
        auth_len: u32,
        body: *const u8,
        body_len: u32,
        out: *mut u8,
        out_cap: u32,
        err: *mut u32,
        days: u32,
        secs: u32,
    ) -> i32;
}

/// BearSSL TLS 1.2 HTTPS 请求（跟随最多 3 次重定向）。
/// 自研 TCP/IP 栈的明文 HTTP GET。HTTPS 由 BearSSL TLS 通道完成。
pub unsafe fn http_get(url: &str, out: &mut [u8]) -> Option<usize> {
    let (host, path, port) = match parse_url(url) {
        Some(v) => v,
        None => return None,
    };
    let ip = match dns_resolve(host) {
        Some(v) => v,
        None => return None,
    };
    if !tcp_connect(ip, port) {
        return None;
    }
    let mut req = [0u8; 512];
    let mut rl = 0usize;
    for c in "GET ".bytes() { req[rl] = c; rl += 1; }
    for c in path.bytes() {
        if rl < 220 { req[rl] = c; rl += 1; }
    }
    for c in " HTTP/1.0\r\nHost: ".bytes() { req[rl] = c; rl += 1; }
    for c in host.bytes() {
        if rl < 400 { req[rl] = c; rl += 1; }
    }
    for c in "\r\nUser-Agent: HYWOS/1.3.0\r\nAccept: */*\r\nConnection: close\r\n\r\n".bytes() {
        if rl < req.len() { req[rl] = c; rl += 1; }
    }
    if !tcp_send_data(&req[..rl]) {
        return None;
    }
    let buf = &mut *core::ptr::addr_of_mut!(HTTPBUF);
    let mut total = 0usize;
    let mut ms = 0u32;
    while ms < 6000 {
        let mut tmp = [0u8; 1460];
        match tcp_recv(&mut tmp, 400) {
            Some(n) => {
                let mut i = 0;
                while i < n && total < buf.len() {
                    buf[total] = tmp[i];
                    total += 1;
                    i += 1;
                }
                if total >= buf.len() {
                    break;
                }
            }
            None => {
                if TCP.state == 0 { break; }
                ms += 400;
            }
        }
        if TCP.state == 0 {
            break;
        }
    }
    let mut hdr_end = 0usize;
    let mut i = 0;
    while i + 3 < total {
        if buf[i] == b'\r' && buf[i + 1] == b'\n' && buf[i + 2] == b'\r' && buf[i + 3] == b'\n' {
            hdr_end = i + 4;
            break;
        }
        i += 1;
    }
    let body = &buf[hdr_end..total];
    let n = if body.len() > out.len() { out.len() } else { body.len() };
    let mut k = 0;
    while k < n {
        out[k] = body[k];
        k += 1;
    }
    Some(n)
}

pub unsafe fn https_fetch(url: &str, out: &mut [u8]) -> Option<usize> {
    let mut cur: [u8; 300] = [0; 300];
    let mut cur_len = 0usize;
    for c in url.bytes() {
        if cur_len < 299 { cur[cur_len] = c; cur_len += 1; }
    }
    let mut tries = 0;
    while tries < 4 {
        let (host, path, port) = match parse_https(core::str::from_utf8_unchecked(&cur[..cur_len])) {
            Some(v) => v,
            None => return None,
        };
        let ip = match dns_resolve(host) {
            Some(v) => v,
            None => return None,
        };
        let (days, secs) = epoch_time();
        let mut err = 0u32;
        let mut redir: [u8; 300] = [0; 300];
        let mut rlen = 0u32;
        let n = hyw_tls_https_get(
            host.as_ptr(), host.len() as u32,
            ip.as_ptr(), port as u32,
            path.as_ptr(), path.len() as u32,
            out.as_mut_ptr(), out.len() as u32,
            &mut err, days, secs,
            redir.as_mut_ptr(), redir.len() as u32, &mut rlen,
        );
        if n >= 0 {
            return Some(n as usize);
        }
        if err == 6 && rlen > 0 {
            cur_len = 0;
            let mut i = 0usize;
            while i < rlen as usize && cur_len < 299 {
                cur[cur_len] = redir[i];
                cur_len += 1;
                i += 1;
            }
            tries += 1;
            continue;
        }
        return None;
    }
    None
}

/// 单次 HTTPS 请求：返回 (正文长度, 重定向地址字节, 重定向长度)。
/// HTTP 3xx 时正文可能为空，重定向地址非空。
pub unsafe fn https_once(url: &str, out: &mut [u8])
    -> Option<(usize, [u8; 300], usize)> {
    let (host, path, port) = match parse_https(url) {
        Some(v) => v,
        None => return None,
    };
    let ip = match dns_resolve(host) {
        Some(v) => v,
        None => return None,
    };
    let (days, secs) = epoch_time();
    let mut err = 0u32;
    let mut redir: [u8; 300] = [0; 300];
    let mut rlen = 0u32;
    let n = hyw_tls_https_get(
        host.as_ptr(), host.len() as u32,
        ip.as_ptr(), port as u32,
        path.as_ptr(), path.len() as u32,
        out.as_mut_ptr(), out.len() as u32,
        &mut err, days, secs,
        redir.as_mut_ptr(), redir.len() as u32, &mut rlen,
    );
    if n >= 0 {
        return Some((n as usize, [0u8; 300], 0));
    }
    if err == 6 && rlen > 0 {
        let mut r = [0u8; 300];
        let mut i = 0usize;
        while i < rlen as usize && i < 300 { r[i] = redir[i]; i += 1; }
        return Some((0, r, rlen as usize));
    }
    None
}

/// BearSSL TLS 1.2 HTTPS GET，返回响应正文长度。
pub unsafe fn https_get(url: &str, out: &mut [u8]) -> Option<usize> {
    https_fetch(url, out)
}

/// BearSSL TLS 1.2 HTTPS POST（JSON + Bearer）。
pub unsafe fn https_post(url: &str, auth: &[u8], body: &[u8], out: &mut [u8]) -> Option<usize> {
    let (host, path, port) = parse_https(url)?;
    let ip = dns_resolve(host)?;
    let (days, secs) = epoch_time();
    let mut err = 0u32;
    let n = hyw_tls_https_post(
        host.as_ptr(), host.len() as u32,
        ip.as_ptr(), port as u32,
        path.as_ptr(), path.len() as u32,
        auth.as_ptr(), auth.len() as u32,
        body.as_ptr(), body.len() as u32,
        out.as_mut_ptr(), out.len() as u32,
        &mut err, days, secs,
    );
    if n < 0 {
        return None;
    }
    Some(n as usize)
}
