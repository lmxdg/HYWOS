use crate::apps::{self, AppAction, AppState};
use crate::efi::*;
use crate::fs;
use crate::gfx::{rgb, text_width, Gfx};
use crate::hw;
use crate::icon::{icon, AppId};

pub const TB_H: i32 = 44;

pub const TB_APPS: [AppId; 6] = [
    AppId::Terminal,
    AppId::Files,
    AppId::Browser,
    AppId::Settings,
    AppId::Store,
    AppId::Photos,
];

pub const DESK_ICONS: [AppId; 4] = [
    AppId::Files,
    AppId::Terminal,
    AppId::Browser,
    AppId::Security,
];

pub const DOCK_APPS: [AppId; 19] = [
    AppId::Terminal,
    AppId::Files,
    AppId::Settings,
    AppId::Store,
    AppId::About,
    AppId::Browser,
    AppId::Mail,
    AppId::Photos,
    AppId::Music,
    AppId::Calendar,
    AppId::Calculator,
    AppId::Notes,
    AppId::Maps,
    AppId::Clock,
    AppId::Camera,
    AppId::Videos,
    AppId::Contacts,
    AppId::Messages,
    AppId::Security,
];

pub struct Win {
    pub id: AppId,
    pub open: bool,
    pub min: bool,
    pub max: bool,
    pub x: i32,
    pub y: i32,
    pub w: i32,
    pub h: i32,
    pub rx: i32,
    pub ry: i32,
    pub rw: i32,
    pub rh: i32,
    pub app: AppState,
}

static mut WINS: [Win; 3] = unsafe { core::mem::zeroed() };
pub const UI_MAX_PIX: usize = 1920 * 1080;
static mut BG: [u32; UI_MAX_PIX] = [0; UI_MAX_PIX];
static mut SNAP: [u32; UI_MAX_PIX] = [0; UI_MAX_PIX];
static mut BACK: [u32; UI_MAX_PIX] = [0; UI_MAX_PIX];
static mut BG_OK: bool = false;
static mut FOCUS: usize = 0;
static mut SHOT_MSG: [u8; 64] = [0; 64];
static mut SHOT_MSG_LEN: usize = 0;

pub struct Ui {
    pub front: Gfx,
    pub g: Gfx,
    pub input: hw::InputState,
    pub launchpad: bool,
    pub lp_t: i32,
    pub search: [u8; 24],
    pub search_len: usize,
    pub frame: u32,
    pub hover: i32,
    pub shot_flash: i32,
    pub drag: i32,
    pub drag_dx: i32,
    pub drag_dy: i32,
    pub menu: bool,
    pub menu_x: i32,
    pub menu_y: i32,
    pub desk_sel: i32,
    pub last_click_frame: u32,
    pub last_click_idx: i32,
    pub all_min: bool,
    pub control_center: bool,
    pub egg_toast: u16,
    pub egg_toast_text: [u8; 64],
    pub egg_toast_len: usize,
    pub egg_seen: u32,
    pub egg_seq_pos: u8,
    pub wanim: [u8; 3],
    pub wt: [u32; 3],
    pub lp_anim: i32,
    pub lp_closing: bool,
    pub cc_anim: i32,
    pub dock_e: [i32; 12],
}

impl Ui {
    pub unsafe fn new(front: Gfx) -> Ui {
        let cx = front.w as i32 / 2;
        let cy = front.h as i32 / 2;
        let n = front.w * front.h;
        let back_ptr = core::ptr::addr_of_mut!(BACK) as *mut u32;
        let g = if n <= UI_MAX_PIX {
            Gfx {
                fb: back_ptr, w: front.w, h: front.h, stride: front.w, swap: false, ok: front.ok,
                phys_fb: back_ptr, phys_w: front.w, phys_h: front.h, phys_stride: front.w,
                scale: front.scale, direct: true,
            }
        } else {
            Gfx {
                fb: front.fb, w: front.w, h: front.h, stride: front.stride, swap: front.swap, ok: front.ok,
                phys_fb: front.phys_fb, phys_w: front.phys_w, phys_h: front.phys_h,
                phys_stride: front.phys_stride, scale: front.scale, direct: front.direct,
            }
        };
        let mut ui = Ui {
            front,
            g,
            input: hw::InputState::new(cx, cy),
            launchpad: false,
            lp_t: 0,
            search: [0; 24],
            search_len: 0,
            frame: 0,
            hover: -1,
            shot_flash: 0,
            drag: -1,
            drag_dx: 0,
            drag_dy: 0,
            menu: false,
            menu_x: 0,
            menu_y: 0,
            desk_sel: -1,
            last_click_frame: 0,
            last_click_idx: -1,
            all_min: false,
            control_center: false,
            egg_toast: 0,
            egg_toast_text: [0; 64],
            egg_toast_len: 0,
            egg_seen: 0,
            egg_seq_pos: 0,
            wanim: [0; 3],
            wt: [0; 3],
            lp_anim: 0,
            lp_closing: false,
            cc_anim: 0,
            dock_e: [0; 12],
        };
        load_wallpaper();
        ui.wallpaper();
        ui.snapshot_bg();
        ui.present();
        ui
    }

    fn present(&self) {
        unsafe {
            let n = self.g.w * self.g.h;
            if n == 0 { return; }
            if self.g.fb == self.front.fb {
                self.front.flush();
                return;
            }
            let src = core::slice::from_raw_parts(self.g.fb, n);
            let swap = self.front.swap;
            let fw = self.front.w;
            let fstride = self.front.stride;
            let fh = self.front.h;
            let dst = core::slice::from_raw_parts_mut(self.front.fb, fstride * fh);
            if fstride == fw {
                let mut i = 0;
                while i < n {
                    let c = src[i];
                    dst[i] = if swap {
                        ((c & 0xff) << 16) | (c & 0x00ff00) | ((c >> 16) & 0xff) | 0xff00_0000
                    } else {
                        c | 0xff00_0000
                    };
                    i += 1;
                }
            } else {
                let mut y = 0;
                while y < fh {
                    let mut x = 0;
                    while x < fw {
                        let c = src[y * fw + x];
                        dst[y * fstride + x] = if swap {
                            ((c & 0xff) << 16) | (c & 0x00ff00) | ((c >> 16) & 0xff) | 0xff00_0000
                        } else {
                            c | 0xff00_0000
                        };
                        x += 1;
                    }
                    y += 1;
                }
            }
        }
        self.front.flush();
    }

    fn w(&self) -> i32 { self.g.w as i32 }
    fn h(&self) -> i32 { self.g.h as i32 }

    fn wallpaper(&self) {
        wall_paint(&self.g, unsafe { WALLPAPER });
    }

    pub unsafe fn set_wallpaper(&mut self, idx: usize) {
        WALLPAPER = idx % 5;
        save_wallpaper(WALLPAPER);
        self.wallpaper();
        self.snapshot_bg();
    }

    unsafe fn snapshot_bg(&mut self) {
        let n = self.g.w * self.g.h;
        let bg = &mut *core::ptr::addr_of_mut!(BG);
        BG_OK = n <= bg.len();
        if BG_OK {
            self.g.snapshot(&mut bg[..n]);
        }
    }

    fn restore_bg(&self) {
        unsafe {
            if !BG_OK {
                self.wallpaper();
                return;
            }
            let w = self.g.w;
            let h = self.g.h;
            let stride = self.g.stride;
            let swap = self.g.swap;
            let bg = &*core::ptr::addr_of!(BG);
            let dst = core::slice::from_raw_parts_mut(self.g.fb, stride * h);
            if stride == w {
                let mut i = 0;
                while i < w * h {
                    dst[i] = if swap {
                        ((bg[i] & 0xff) << 16) | (bg[i] & 0x00ff00) | ((bg[i] >> 16) & 0xff)
                    } else {
                        bg[i]
                    };
                    i += 1;
                }
            } else {
                let mut yy = 0;
                while yy < h {
                    let mut xx = 0;
                    while xx < w {
                        let c = bg[yy * w + xx];
                        dst[yy * stride + xx] = if swap {
                            ((c & 0xff) << 16) | (c & 0x00ff00) | ((c >> 16) & 0xff)
                        } else {
                            c
                        };
                        xx += 1;
                    }
                    yy += 1;
                }
            }
        }
    }

    fn run_slots(&self) -> ([i32; 3], usize) {
        let wins = unsafe { &*core::ptr::addr_of!(WINS) };
        let mut out = [-1i32; 3];
        let mut n = 0usize;
        let mut i = 0;
        while i < 3 {
            if wins[i].open {
                let mut fixed = false;
                let mut k = 0;
                while k < TB_APPS.len() {
                    if TB_APPS[k] == wins[i].id { fixed = true; }
                    k += 1;
                }
                if !fixed {
                    out[n] = i as i32;
                    n += 1;
                }
            }
            i += 1;
        }
        (out, n)
    }

    fn dock_geom(&self) -> (i32, i32, i32, i32) {
        let (_, rn) = self.run_slots();
        let n = TB_APPS.len() as i32 + rn as i32;
        let iw = 46i32;
        let gap = 10i32;
        let pad = 14i32;
        let w = n * iw + (n - 1).max(0) * gap + pad * 2;
        let h = 62i32;
        let x = (self.w() - w) / 2;
        let y = self.h() - h - 12;
        (x, y, w, h)
    }

    fn dock_slot_at(&self, mx: i32, my: i32) -> Option<i32> {
        let (x, y, w, h) = self.dock_geom();
        if mx < x || mx >= x + w || my < y || my >= y + h {
            return None;
        }
        let (_, rn) = self.run_slots();
        let total = TB_APPS.len() as i32 + rn as i32;
        let iw = 46i32;
        let gap = 10i32;
        let pad = 14i32;
        let rel = mx - (x + pad);
        if rel < 0 {
            return None;
        }
        let slot = rel / (iw + gap);
        if rel - slot * (iw + gap) >= iw || slot >= total {
            return None;
        }
        Some(1 + slot)
    }

    fn tb_slot_at(&self, mx: i32, my: i32) -> i32 {
        if my >= TB_H {
            return self.dock_slot_at(mx, my).unwrap_or(-1);
        }
        if mx < 150 {
            return 0;
        }
        let sx = self.w() / 2 - 140;
        if mx >= sx && mx < sx + 280 {
            return -2;
        }
        if mx >= self.w() - 64 {
            return -4;
        }
        -1
    }

    fn draw_start_mark(&self, cx: i32, cy: i32, sz: i32) {
        let g = &self.g;
        g.blit_rgba(
            cx - sz / 2,
            cy - sz / 2,
            sz,
            sz,
            &crate::logo::LOGO_RGBA,
            crate::logo::LOGO_SIZE as i32,
            crate::logo::LOGO_SIZE as i32,
        );
    }

    fn cc_geom(&self) -> (i32, i32, i32, i32) {
        let pw = 360i32;
        let ph = 330i32;
        (self.w() - pw - 12, TB_H + 10, pw, ph)
    }

    unsafe fn draw_cc(&self) {
        let g = &self.g;
        let (px, py0, pw, ph) = self.cc_geom();
        let e = self.cc_anim;
        let py = py0 - 16 * (10 - e) / 10;
        let nic = crate::net::info();
        let nc = crate::netstack::cfg();
        g.round_rect(px - 6, py - 6, pw + 12, ph + 12, 18, 0x000000, 90);
        g.vgrad(px, py, pw, ph, rgb(18, 25, 40), rgb(10, 14, 24));
        g.round_rect_outline(px, py, pw, ph, 16, rgb(84, 206, 190), 70);
        g.text(px + 18, py + 14, "控制中心", rgb(236, 244, 255), 1);
        g.text(px + pw - 106, py + 15, "AURORA 2.0", rgb(84, 206, 190), 1);

        /* 网络卡片 + 重新 DHCP */
        g.round_rect(px + 16, py + 44, pw - 32, 72, 12, rgb(26, 37, 58), 255);
        g.round_rect_outline(px + 16, py + 44, pw - 32, 72, 12, rgb(84, 206, 190), 48);
        let dot = if nic.present && nc.ready { rgb(84, 214, 150) } else if nic.present { rgb(246, 190, 82) } else { rgb(180, 110, 110) };
        g.circle(px + 34, py + 66, 6, dot, 255);
        g.text(px + 46, py + 57, if nic.present { "Intel e1000" } else { "未发现 e1000" }, rgb(226, 236, 252), 1);
        let mut ib = [0u8; 48];
        let mut il = 0usize;
        if nc.ready {
            il = crate::net::fmt_ip(&mut ib, nc.ip);
        } else {
            for ch in "等待 DHCP 地址".bytes() { ib[il] = ch; il += 1; }
        }
        g.text(px + 34, py + 82, core::str::from_utf8_unchecked(&ib[..il]), rgb(150, 168, 196), 1);
        let bx = px + pw - 104;
        g.round_rect(bx, py + 56, 84, 26, 8, if nic.present { rgb(40, 126, 112) } else { rgb(62, 66, 78) }, 255);
        g.text_center(bx + 42, py + 62, "DHCP", rgb(220, 244, 240), 1);

        /* 状态胶囊 */
        let tiles = ["网络", "勿扰", "夜间"];
        let tw = (pw - 48) / 3;
        let mut i = 0;
        while i < 3 {
            let tx = px + 16 + i as i32 * (tw + 8);
            g.round_rect(tx, py + 126, tw, 40, 10, rgb(24, 33, 52), 255);
            let on = i == 0 && nic.present;
            g.circle(tx + 16, py + 146, 4, if on { rgb(84, 214, 150) } else { rgb(92, 102, 122) }, 255);
            g.text(tx + 28, py + 138, tiles[i as usize], rgb(206, 218, 238), 1);
            i += 1;
        }

        let mut b = [0u8; 8];
        g.text(px + 18, py + 188, "亮度", rgb(192, 204, 224), 1);
        let mut l = hw::num2(&mut b, crate::display::brightness(), 1);
        b[l] = b'%'; l += 1;
        g.text(px + 76, py + 188, core::str::from_utf8_unchecked(&b[..l]), rgb(140, 160, 188), 1);
        let tr = px + 112;
        let tw2 = pw - 132;
        g.round_rect(tr, py + 192, tw2, 6, 3, rgb(48, 60, 82), 255);
        let bl = (tw2 as u32 * crate::display::brightness() as u32 / 100) as i32;
        g.round_rect(tr, py + 192, bl.max(6), 6, 3, rgb(84, 206, 190), 255);
        g.circle(tr + bl, py + 195, 7, rgb(236, 252, 250), 255);

        g.text(px + 18, py + 228, "音量", rgb(192, 204, 224), 1);
        let mut l2 = hw::num2(&mut b, crate::display::volume(), 1);
        b[l2] = b'%'; l2 += 1;
        g.text(px + 76, py + 228, core::str::from_utf8_unchecked(&b[..l2]), rgb(140, 160, 188), 1);
        g.round_rect(tr, py + 232, tw2, 6, 3, rgb(48, 60, 82), 255);
        let vl = (tw2 as u32 * crate::display::volume() as u32 / 100) as i32;
        g.round_rect(tr, py + 232, vl.max(6), 6, 3, rgb(140, 130, 255), 255);
        g.circle(tr + vl, py + 235, 7, rgb(244, 242, 255), 255);

        g.round_rect(px + 18, py + 272, 154, 36, 10, rgb(42, 74, 116), 255);
        g.text_center(px + 95, py + 281, "重启", rgb(228, 240, 255), 1);
        g.round_rect(px + 186, py + 272, 156, 36, 10, rgb(128, 52, 60), 255);
        g.text_center(px + 264, py + 281, "关机", rgb(255, 232, 234), 1);
        if nc.ready {
            let mut fb = [0u8; 64];
            let mut fl = 0usize;
            for ch in "DNS ".bytes() { fb[fl] = ch; fl += 1; }
            fl += crate::net::fmt_ip(&mut fb[fl..], nc.dns);
            g.text(px + 18, py + 312, core::str::from_utf8_unchecked(&fb[..fl]), rgb(120, 140, 166), 1);
        } else {
            g.text(px + 18, py + 312, "DHCP / DNS 等待网络", rgb(120, 140, 166), 1);
        }
    }

    unsafe fn cc_click(&mut self) -> bool {
        let (px, py, pw, ph) = self.cc_geom();
        let mx = self.input.x;
        let my = self.input.y;
        if mx < px || mx >= px + pw || my < py || my >= py + ph {
            return false;
        }
        let nic = crate::net::info();
        if mx >= px + pw - 110 && mx < px + pw - 16 && my >= py + 52 && my < py + 88 {
            if nic.present {
                crate::netstack::dhcp();
            }
            return true;
        }
        let tr = px + 112;
        let tw2 = pw - 132;
        if my >= py + 184 && my < py + 206 && mx >= tr && mx < tr + tw2 {
            let v = ((mx - tr) * 100 / tw2).clamp(0, 100) as u32;
            crate::display::set_brightness(v);
            return true;
        }
        if my >= py + 224 && my < py + 246 && mx >= tr && mx < tr + tw2 {
            let v = ((mx - tr) * 100 / tw2).clamp(0, 100) as u32;
            crate::display::set_volume(v);
            return true;
        }
        if my >= py + 268 && my < py + 312 {
            if mx >= px + 18 && mx < px + 172 {
                crate::power::reboot();
            } else if mx >= px + 186 && mx < px + 342 {
                crate::power::shutdown();
            }
        }
        true
    }

    unsafe fn draw_taskbar(&self) {
        let g = &self.g;
        let w = self.w();
        let cy = TB_H / 2;
        g.vgrad(0, 0, w, TB_H, rgb(9, 14, 25), rgb(17, 25, 42));
        g.rect(0, TB_H - 1, w, 1, rgb(84, 206, 190), 55);
        g.rect(0, 0, w, 1, rgb(255, 255, 255), 22);

        /* 品牌 / 启动器 */
        if self.hover == 0 {
            g.round_rect(8, 4, 138, TB_H - 8, 12, rgb(84, 206, 190), 26);
        }
        self.draw_start_mark(28, cy, 26);
        g.text(46, 7, "HYWOS", rgb(236, 244, 255), 1);
        g.text(46, 24, "1.3.0 · AURORA", rgb(84, 206, 190), 1);

        /* 全局搜索 */
        let sx = w / 2 - 140;
        let sy = 8;
        if self.hover == -2 {
            g.round_rect(sx - 2, sy - 2, 284, 32, 16, rgb(84, 206, 190), 45);
        }
        g.round_rect(sx, sy, 280, 28, 14, rgb(24, 33, 52), 255);
        g.round_rect_outline(sx, sy, 280, 28, 14, rgb(255, 255, 255), 28);
        g.ring(sx + 20, cy, 6, 1, rgb(148, 164, 188), 220);
        g.line(sx + 24, cy + 4, sx + 28, cy + 8, rgb(148, 164, 188), 220);
        g.text(sx + 38, cy - 7, "搜索应用与命令", rgb(138, 152, 174), 1);

        /* 网络 / 时钟 / 电池 / 控制中心 */
        let nic = crate::net::info();
        let nc = crate::netstack::cfg();
        let ncol = if nic.present && nc.ready { rgb(84, 214, 150) } else if nic.present { rgb(246, 190, 82) } else { rgb(190, 110, 116) };
        g.circle(w - 330, cy, 4, ncol, 255);
        g.text(w - 320, 7, if nic.present { "e1000" } else { "无网络" }, rgb(210, 222, 240), 1);
        let mut nb = [0u8; 32];
        let mut nl = 0usize;
        if nc.ready {
            nl = crate::net::fmt_ip(&mut nb, nc.ip);
        } else {
            for ch in "未连接".bytes() { nb[nl] = ch; nl += 1; }
        }
        g.text(w - 320, 24, core::str::from_utf8_unchecked(&nb[..nl]), rgb(126, 142, 166), 1);

        let mut tb = [0u8; 8];
        let mut d2 = [0u8; 8];
        let mut tl = 0usize;
        let mut dl = 0usize;
        match hw::cached_time() {
            Some(t) if t.hour <= 23 && t.minute <= 59 => {
                tl += hw::num2(&mut tb[tl..], t.hour as u32, 2);
                tb[tl] = b':'; tl += 1;
                tl += hw::num2(&mut tb[tl..], t.minute as u32, 2);
                if t.month >= 1 && t.month <= 12 && t.day >= 1 && t.day <= 31 {
                    dl += hw::num2(&mut d2[dl..], t.month as u32, 2);
                    d2[dl] = b'-'; dl += 1;
                    dl += hw::num2(&mut d2[dl..], t.day as u32, 2);
                }
            }
            _ => { for ch in b"--:--".iter() { tb[tl] = *ch; tl += 1; } }
        }
        g.text(w - 196, 7, core::str::from_utf8_unchecked(&tb[..tl]), rgb(236, 244, 255), 1);
        if dl > 0 {
            g.text(w - 196, 24, core::str::from_utf8_unchecked(&d2[..dl]), rgb(140, 154, 176), 1);
        }

        g.round_rect(w - 366, cy - 5, 18, 10, 3, rgb(134, 146, 164), 200);
        g.rect(w - 347, cy - 2, 2, 4, rgb(134, 146, 164), 200);
        g.rect(w - 364, cy - 4, 12, 8, rgb(84, 214, 150), 240);

        if self.hover == -4 {
            g.round_rect(w - 60, 6, 48, TB_H - 12, 12, rgb(84, 206, 190), 30);
        }
        let ccx = w - 44;
        g.round_rect(ccx, cy - 7, 20, 3, 1, rgb(202, 214, 232), 230);
        g.circle(ccx + 6, cy - 6, 3, rgb(84, 206, 190), 255);
        g.round_rect(ccx, cy, 20, 3, 1, rgb(202, 214, 232), 230);
        g.circle(ccx + 15, cy + 1, 3, rgb(84, 206, 190), 255);
        g.round_rect(ccx, cy + 7, 20, 3, 1, rgb(202, 214, 232), 230);
        g.circle(ccx + 9, cy + 8, 3, rgb(84, 206, 190), 255);

        let msg = &*core::ptr::addr_of!(SHOT_MSG);
        let ml = SHOT_MSG_LEN;
        if ml > 0 {
            g.text(w / 2 + 160, 15, core::str::from_utf8_unchecked(&msg[..ml]), rgb(140, 230, 190), 1);
        }
    }

    unsafe fn draw_dock(&self) {
        let g = &self.g;
        let (dx, dy, dw, dh) = self.dock_geom();
        let (runs, rn) = self.run_slots();
        let wins = &*core::ptr::addr_of!(WINS);
        let total = TB_APPS.len() as i32 + rn as i32;
        g.round_rect(dx - 4, dy + 4, dw + 8, dh + 4, 18, 0x000000, 70);
        g.vgrad(dx, dy, dw, dh, rgb(24, 33, 52), rgb(14, 20, 34));
        g.round_rect_outline(dx, dy, dw, dh, 16, rgb(255, 255, 255), 30);
        g.rect(dx + dw / 2 - 30, dy + 1, 60, 1, rgb(84, 206, 190), 130);

        let iw = 46i32;
        let gap = 10i32;
        let pad = 14i32;
        let mut i = 0;
        while i < total {
            let slot = 1 + i;
            let bx = dx + pad + i * (iw + gap);
            let ei = (slot - 1) as usize;
            let lift = if ei < 12 { self.dock_e[ei] * 7 / 100 } else { 0 };
            let by = dy + 8 - lift;
            let mut run_win = usize::MAX;
            let id = if i < TB_APPS.len() as i32 {
                let id = TB_APPS[i as usize];
                let mut k = 0;
                while k < 3 {
                    if wins[k].open && wins[k].id == id { run_win = k; }
                    k += 1;
                }
                id
            } else {
                let idx = runs[(i - TB_APPS.len() as i32) as usize] as usize;
                run_win = idx;
                if idx < 3 { wins[idx].id } else { AppId::Terminal }
            };
            if self.hover == slot {
                g.round_rect(bx - 4, by - 4, iw + 8, iw + 8, 14, rgb(84, 206, 190), 34);
            }
            g.blit_rgba(bx, by, iw, iw, icon(id), 64, 64);
            if run_win != usize::MAX && wins[run_win].open {
                let focused = FOCUS == run_win && !wins[run_win].min;
                g.circle(bx + iw / 2, dy + dh - 7, if focused { 3 } else { 2 }, rgb(84, 206, 190), if focused { 255 } else { 150 });
            }
            i += 1;
        }
        if self.hover >= 1 && self.hover <= total {
            let idx = (self.hover - 1) as usize;
            let label = if idx < TB_APPS.len() { TB_APPS[idx].name() } else { "窗口" };
            let lw = text_width(label, 1) + 24;
            let cx = dx + pad + idx as i32 * (iw + gap) + iw / 2;
            g.round_rect(cx - lw / 2, dy - 30, lw, 24, 8, rgb(20, 28, 44), 245);
            g.round_rect_outline(cx - lw / 2, dy - 30, lw, 24, 8, rgb(84, 206, 190), 50);
            g.text_center(cx, dy - 25, label, rgb(226, 238, 252), 1);
        }
    }

    unsafe fn anim_rect(&self, i: usize) -> (i32, i32, i32, i32) {
        let wins = &*core::ptr::addr_of!(WINS);
        let mut x = wins[i].x;
        let mut y = wins[i].y;
        let mut w = wins[i].w;
        let mut h = wins[i].h;
        let k = self.wanim[i];
        if k != 0 {
            let t = self.wt[i] as f32 / 10.0;
            let e = if k == 1 { 1.0 - (1.0 - t) * (1.0 - t) * (1.0 - t) } else { t * t * t };
            let sc = if k == 1 { 0.86 + 0.14 * e } else { 1.0 - 0.16 * e };
            let nw = (w as f32 * sc) as i32;
            let nh = (h as f32 * sc) as i32;
            let (tx, ty) = if k == 3 { (self.w() / 2, self.h() - 46) } else { (x + w / 2, y + h / 2) };
            x = tx - nw / 2;
            y = ty - nh / 2;
            w = nw;
            h = nh;
        }
        (x, y, w, h)
    }

    unsafe fn draw_window(&self, i: usize, focus: bool) {
        let wins = &mut *core::ptr::addr_of_mut!(WINS);
        if !wins[i].open || wins[i].min { return; }
        let (ax, ay, aw, ah) = self.anim_rect(i);
        apps::draw(&mut wins[i].app, wins[i].id, &self.g, ax, ay, aw, ah, focus);
    }

    fn draw_cursor(&self) {
        let g = &self.g;
        let x = self.input.x;
        let y = self.input.y;
        if self.input.down {
            g.circle(x, y, 9, rgb(255, 255, 255), 60);
        }
        let pts = [(0i32, 0i32), (0, 18), (5, 13), (9, 20), (12, 18), (8, 11), (14, 11)];
        let mut i = 0;
        while i < pts.len() {
            let j = if i + 1 < pts.len() { i + 1 } else { 0 };
            g.tri(x + pts[i].0 + 1, y + pts[i].1 + 1, x + pts[j].0 + 1, y + pts[j].1 + 1, x + 6, y + 9, 0x000000, 90);
            i += 1;
        }
        i = 0;
        while i < pts.len() {
            let j = if i + 1 < pts.len() { i + 1 } else { 0 };
            g.tri(x + pts[i].0, y + pts[i].1, x + pts[j].0, y + pts[j].1, x + 6, y + 9, rgb(250, 252, 255), 245);
            i += 1;
        }
    }

    fn filtered(&self) -> ([AppId; 22], usize) {
        let mut out = [AppId::Terminal; 22];
        let mut n = 0;
        let mut i = 0;
        while i < 22 {
            let a = AppId::from_index(i);
            if self.matches(a) { out[n] = a; n += 1; }
            i += 1;
        }
        (out, n)
    }

    fn matches(&self, a: AppId) -> bool {
        if self.search_len == 0 { return true; }
        let q = &self.search[..self.search_len];
        let mut name = [0u8; 32];
        let mut nl = 0;
        for c in a.name().bytes() {
            name[nl] = if c >= b'A' && c <= b'Z' { c + 32 } else { c };
            nl += 1;
        }
        let mut id = [0u8; 24];
        let mut il = 0;
        for c in a.id_str().bytes() {
            id[il] = if c >= b'A' && c <= b'Z' { c + 32 } else { c };
            il += 1;
        }
        if self.contains(&name[..nl], q) { return true; }
        self.contains(&id[..il], q)
    }

    fn contains(&self, hay: &[u8], needle: &[u8]) -> bool {
        if needle.len() > hay.len() { return false; }
        let mut i = 0;
        while i + needle.len() <= hay.len() {
            let mut k = 0;
            while k < needle.len() && hay[i + k] == needle[k] { k += 1; }
            if k == needle.len() { return true; }
            i += 1;
        }
        false
    }

    fn start_geom(&self) -> (i32, i32, i32, i32) {
        let pw = 700i32;
        let ph = 620i32;
        let px = (self.w() - pw) / 2;
        let mut py = TB_H + 10;
        if py + ph > self.h() - 8 { py = self.h() - ph - 8; }
        if py < TB_H + 4 { py = TB_H + 4; }
        (px, py, pw, ph)
    }

    unsafe fn draw_start(&self) {
        let g = &self.g;
        let (px, py, pw, ph) = self.start_geom();
        let e = self.lp_anim as i32;
        g.rect(0, TB_H, self.w(), self.h() - TB_H, rgb(3, 7, 15), (120 * e / 10) as u8);
        let py = py + 36 * (10 - e) / 10;
        g.round_rect(px - 8, py - 8, pw + 16, ph + 16, 24, 0x000000, (80 * e / 10) as u8);
        g.vgrad(px, py, pw, ph, rgb(20, 28, 46), rgb(10, 15, 26));
        g.round_rect_outline(px, py, pw, ph, 20, rgb(84, 206, 190), 70);
        g.rect(px + 40, py + 1, pw - 80, 1, rgb(84, 206, 190), 150);
        g.text(px + 34, py + 22, "应用启动器", rgb(236, 246, 255), 2);
        g.text(px + pw - 152, py + 28, "AURORA 2.0", rgb(84, 206, 190), 1);
        g.text(px + 36, py + 62, "所有应用", rgb(196, 210, 232), 1);
        let (apps, n) = self.filtered();
        let mut cb = [0u8; 24];
        let mut cl = 0usize;
        cl += hw::num2(&mut cb[cl..], n as u32, 1);
        for ch in " 个应用".bytes() { cb[cl] = ch; cl += 1; }
        g.text(px + 120, py + 62, core::str::from_utf8_unchecked(&cb[..cl]), rgb(116, 134, 160), 1);

        let sx = px + 34;
        let sy = py + 84;
        g.round_rect(sx, sy, pw - 68, 38, 19, rgb(28, 40, 62), 255);
        g.round_rect_outline(sx, sy, pw - 68, 38, 19, rgb(255, 255, 255), 26);
        g.ring(sx + 22, sy + 19, 7, 2, rgb(150, 170, 196), 220);
        g.line(sx + 28, sy + 25, sx + 34, sy + 31, rgb(150, 170, 196), 220);
        if self.search_len > 0 {
            let q = core::str::from_utf8_unchecked(&self.search[..self.search_len]);
            g.text(sx + 46, sy + 10, q, rgb(240, 246, 255), 1);
            if (self.frame / 18) % 2 == 0 {
                g.rect(sx + 46 + text_width(q, 1), sy + 10, 6, 16, rgb(84, 206, 190), 220);
            }
        } else {
            g.text(sx + 46, sy + 10, "搜索应用、文件与命令", rgb(140, 156, 180), 1);
        }

        let cols = 5i32;
        let cw = 128i32;
        let chh = 92i32;
        let gx = px + 34;
        let gy = py + 134;
        let mut i = 0;
        while i < n {
            let col = i as i32 % cols;
            let row = i as i32 / cols;
            let cx = gx + col * cw;
            let cy = gy + row * chh;
            let hov = self.hover == 100 + i as i32;
            if hov {
                g.round_rect(cx - 4, cy - 6, cw - 8, 90, 14, rgb(84, 206, 190), 24);
                g.round_rect_outline(cx - 4, cy - 6, cw - 8, 90, 14, rgb(84, 206, 190), 92);
            }
            g.blit_rgba(cx + 36, cy, 48, 48, icon(apps[i]), 64, 64);
            let nw = text_width(apps[i].name(), 1);
            g.text_a(cx + 60 - nw / 2, cy + 56, apps[i].name(), if hov { rgb(240, 250, 255) } else { rgb(210, 222, 240) }, 1, 235);
            i += 1;
        }
        if n == 0 {
            g.text_center(px + pw / 2, py + 250, "没有匹配的应用", rgb(210, 222, 240), 1);
        }

        let by = py + ph - 54;
        g.rect(px + 34, by - 14, pw - 68, 1, rgb(255, 255, 255), 22);
        g.circle(px + 48, by + 18, 16, rgb(44, 114, 142), 255);
        g.text(px + 46, by + 11, "U", rgb(220, 248, 244), 1);
        g.text(px + 74, by + 9, "user", rgb(232, 242, 255), 1);
        g.text(px + 74, by + 26, "HYWOS · Aurora 2.0", rgb(132, 152, 178), 1);
        let sx2 = px + pw - 92;
        if self.hover == 200 { g.round_rect(sx2 - 8, by + 2, 40, 32, 10, rgb(84, 206, 190), 34); }
        g.circle(sx2 + 11, by + 18, 9, rgb(84, 206, 190), 210);
        g.circle(sx2 + 11, by + 18, 4, rgb(12, 20, 32), 255);
        let cx2 = px + pw - 46;
        if self.hover == 201 { g.round_rect(cx2 - 8, by + 2, 40, 32, 10, rgb(84, 206, 190), 34); }
        g.line(cx2 + 2, by + 10, cx2 + 18, by + 26, rgb(196, 214, 236), 230);
        g.line(cx2 + 18, by + 10, cx2 + 2, by + 26, rgb(196, 214, 236), 230);
        g.text_center(px + pw / 2, py + ph - 18, "HYWOS 1.3.0", rgb(104, 122, 148), 1);
    }

    unsafe fn draw_desk_icons(&self) {
        let g = &self.g;
        let mut i = 0;
        while i < DESK_ICONS.len() {
            let x = 18;
            let y = TB_H + 18 + i as i32 * 96;
            let tw = 74i32;
            let th = 88i32;
            if self.desk_sel == i as i32 {
                g.round_rect(x - 4, y - 6, tw + 8, th + 8, 16, rgb(84, 206, 190), 24);
                g.round_rect_outline(x - 4, y - 6, tw + 8, th + 8, 16, rgb(84, 206, 190), 110);
            }
            g.round_rect(x, y, tw, th, 14, rgb(15, 22, 37), 140);
            g.round_rect_outline(x, y, tw, th, 14, rgb(255, 255, 255), 26);
            g.blit_rgba(x + 16, y + 8, 42, 42, icon(DESK_ICONS[i]), 64, 64);
            let nm = DESK_ICONS[i].name();
            let nw = text_width(nm, 1);
            g.text_a(x + tw / 2 - nw / 2, y + 60, nm, rgb(232, 242, 255), 1, 238);
            i += 1;
        }
    }

    fn desk_icon_at(&self, mx: i32, my: i32) -> Option<usize> {
        let mut i = 0usize;
        while i < DESK_ICONS.len() {
            let x = 18 - 4;
            let y = TB_H + 18 + i as i32 * 96 - 6;
            if mx >= x && mx < x + 82 && my >= y && my < y + 100 {
                return Some(i);
            }
            i += 1;
        }
        None
    }

    unsafe fn click_taskbar(&mut self, action: &mut AppAction) {
        let slot = self.tb_slot_at(self.input.x, self.input.y);
        if slot == -4 {
            self.control_center = !self.control_center;
            if self.control_center {
                self.close_launchpad();
                self.menu = false;
            }
        } else if slot == -2 {
            self.launchpad = true;
            self.lp_t = 16;
            self.search_len = 0;
            self.menu = false;
            self.control_center = false;
        } else if slot == 0 {
            self.launchpad = !self.launchpad;
            self.lp_closing = false;
            self.lp_t = 0;
            self.search_len = 0;
            self.menu = false;
            self.control_center = false;
        }
        let _ = action;
    }

    unsafe fn click_dock(&mut self, slot: i32) {
        let idx = (slot - 1) as usize;
        let (runs, rn) = self.run_slots();
        let wins = &mut *core::ptr::addr_of_mut!(WINS);
        let mut target = usize::MAX;
        if idx < TB_APPS.len() {
            let id = TB_APPS[idx];
            let mut k = 0;
            while k < 3 {
                if wins[k].open && wins[k].id == id {
                    target = k;
                }
                k += 1;
            }
            if target == usize::MAX {
                self.open_app(id);
                return;
            }
        } else {
            let ri = idx - TB_APPS.len();
            if ri >= rn {
                return;
            }
            target = runs[ri] as usize;
            if target >= 3 || !wins[target].open {
                return;
            }
        }
        if !wins[target].min && FOCUS == target {
            if self.wanim[target] == 0 {
                self.wanim[target] = 3;
                self.wt[target] = 0;
            }
            let mut last = usize::MAX;
            let mut k = 0;
            while k < 3 {
                if wins[k].open && !wins[k].min {
                    last = k;
                }
                k += 1;
            }
            FOCUS = if last != usize::MAX { last } else { 0 };
        } else {
            wins[target].min = false;
            FOCUS = target;
        }
        self.close_launchpad();
        self.lp_t = 0;
        self.search_len = 0;
    }

    fn close_launchpad(&mut self) {
        if self.launchpad && !self.lp_closing {
            self.lp_closing = true;
        }
    }

    unsafe fn request_close(&mut self, idx: usize) {
        if idx >= 3 { return; }
        let wins = &*core::ptr::addr_of!(WINS);
        if !wins[idx].open { return; }
        if self.wanim[idx] == 0 {
            self.wanim[idx] = 2;
            self.wt[idx] = 0;
        }
    }

    unsafe fn step_anim(&mut self) {
        let mut i = 0;
        while i < 3 {
            if self.wanim[i] != 0 {
                if self.wt[i] < 10 {
                    self.wt[i] += 1;
                } else {
                    let k = self.wanim[i];
                    self.wanim[i] = 0;
                    self.wt[i] = 0;
                    if k == 2 {
                        self.close_window(i);
                    } else if k == 3 {
                        unsafe {
                            let wins = &mut *core::ptr::addr_of_mut!(WINS);
                            wins[i].min = true;
                            let mut last = usize::MAX;
                            let mut k2 = 0;
                            while k2 < 3 {
                                if wins[k2].open && !wins[k2].min { last = k2; }
                                k2 += 1;
                            }
                            FOCUS = if last != usize::MAX { last } else { 0 };
                        }
                    }
                }
            }
            i += 1;
        }
        if self.launchpad && !self.lp_closing && self.lp_anim < 10 {
            self.lp_anim += 1;
        }
        if self.lp_closing {
            if self.lp_anim > 0 { self.lp_anim -= 1; }
            if self.lp_anim == 0 {
                self.launchpad = false;
                self.lp_closing = false;
                self.search_len = 0;
            }
        }
        if self.control_center && self.cc_anim < 10 { self.cc_anim += 1; }
        if !self.control_center && self.cc_anim > 0 { self.cc_anim -= 1; }
        let mut s = 0;
        while s < 12 {
            let target = if self.hover == 1 + s as i32 { 100 } else { 0 };
            let d = target - self.dock_e[s];
            if d != 0 {
                let step = d / 4 + if d > 0 { 1 } else { -1 };
                self.dock_e[s] += step;
            }
            s += 1;
        }
    }

    unsafe fn open_app(&mut self, id: AppId) {
        let wins = &mut *core::ptr::addr_of_mut!(WINS);
        let mut found = usize::MAX;
        let mut i = 0;
        while i < 3 {
            if wins[i].open && wins[i].id == id { found = i; }
            i += 1;
        }
        if found == usize::MAX {
            let mut slot = usize::MAX;
            let mut k = 0;
            while k < 3 {
                if !wins[k].open { slot = k; break; }
                k += 1;
            }
            if slot == usize::MAX { slot = FOCUS; }
            let (mut w, mut h) = apps::app_size(id);
            let max_h = self.h() - TB_H - 70;
            if h > max_h { h = max_h; }
            if w > self.w() - 40 { w = self.w() - 40; }
            wins[slot].id = id;
            wins[slot].open = true;
            wins[slot].w = w;
            wins[slot].h = h;
            wins[slot].x = (self.w() - w) / 2;
            wins[slot].y = TB_H + 40 + slot as i32 * 14;
            apps::init_state(&mut wins[slot].app, id);
            self.wanim[slot] = 1;
            self.wt[slot] = 0;
            FOCUS = slot;
        } else {
            FOCUS = found;
            wins[found].min = false;
            self.wanim[found] = 1;
            self.wt[found] = 0;
        }
        self.close_launchpad();
        self.lp_t = 0;
        self.search_len = 0;
    }

    unsafe fn toggle_max(&mut self, idx: usize) {
        self.wanim[idx] = 0;
        self.wt[idx] = 0;
        let wins = &mut *core::ptr::addr_of_mut!(WINS);
        if wins[idx].max {
            wins[idx].x = wins[idx].rx;
            wins[idx].y = wins[idx].ry;
            wins[idx].w = wins[idx].rw;
            wins[idx].h = wins[idx].rh;
            wins[idx].max = false;
        } else {
            wins[idx].rx = wins[idx].x;
            wins[idx].ry = wins[idx].y;
            wins[idx].rw = wins[idx].w;
            wins[idx].rh = wins[idx].h;
            wins[idx].x = 0;
            wins[idx].y = TB_H;
            wins[idx].w = self.w();
            wins[idx].h = self.h() - TB_H;
            wins[idx].max = true;
        }
    }

    unsafe fn close_window(&mut self, idx: usize) {
        let wins = &mut *core::ptr::addr_of_mut!(WINS);
        wins[idx].open = false;
        let mut last = 0usize;
        let mut any = false;
        let mut i = 0;
        while i < 3 {
            if wins[i].open { last = i; any = true; }
            i += 1;
        }
        FOCUS = if any { last } else { 0 };
    }

    unsafe fn hit_window(&self, mx: i32, my: i32) -> Option<usize> {
        let wins = &*core::ptr::addr_of!(WINS);
        if wins[FOCUS].open && mx >= wins[FOCUS].x && mx < wins[FOCUS].x + wins[FOCUS].w && my >= wins[FOCUS].y && my < wins[FOCUS].y + wins[FOCUS].h {
            return Some(FOCUS);
        }
        let mut i = 0;
        while i < 3 {
            let w = &wins[i];
            if w.open && mx >= w.x && mx < w.x + w.w && my >= w.y && my < w.y + w.h {
                return Some(i);
            }
            i += 1;
        }
        None
    }

    unsafe fn take_screenshot(&mut self) {
        if self.g.w * self.g.h > UI_MAX_PIX { return; }
        let n = self.g.w * self.g.h;
        let buf = core::slice::from_raw_parts(self.g.fb, self.g.stride * self.g.h);
        let snap = &mut *core::ptr::addr_of_mut!(SNAP);
        let mut y = 0;
        while y < self.g.h {
            let mut x = 0;
            while x < self.g.w {
                let c = buf[y * self.g.stride + x];
                snap[y * self.g.w + x] = if self.g.swap {
                    ((c & 0xff) << 16) | (c & 0x00ff00) | ((c >> 16) & 0xff)
                } else {
                    c
                };
                x += 1;
            }
            y += 1;
        }
        if let Some(num) = fs::screenshot(&snap[..n], self.g.w, self.g.h) {
            let msg = b"Saved: shot-0000.bmp";
            let out = &mut *core::ptr::addr_of_mut!(SHOT_MSG);
            let mut i = 0;
            for c in msg.iter() { out[i] = *c; i += 1; }
            out[24] = b'0' + (num % 10) as u8;
            SHOT_MSG_LEN = i;
        }
    }

    pub unsafe fn tick(&mut self) -> bool {
        self.frame += 1;
        apps::TICK = self.frame;
        crate::ckernel::tick();
        if self.egg_toast > 0 {
            self.egg_toast -= 1;
        }
        let w = self.w();
        let h = self.h();
        self.input.poll(w, h);
        let mut action = AppAction::None;
        if self.drag >= 0 {
            if self.input.down {
                let wins = &mut *core::ptr::addr_of_mut!(WINS);
                let idx = self.drag as usize;
                if idx < 3 && wins[idx].open {
                    let mut nx = self.input.x - self.drag_dx;
                    let mut ny = self.input.y - self.drag_dy;
                    if nx < 40 - wins[idx].w { nx = 40 - wins[idx].w; }
                    if nx > w - 80 { nx = w - 80; }
                    if ny < TB_H { ny = TB_H; }
                    if ny > h - 60 { ny = h - 60; }
                    wins[idx].x = nx;
                    wins[idx].y = ny;
                    wins[idx].max = false;
                }
            } else {
                self.drag = -1;
            }
        }

        if self.launchpad {
            if self.lp_t < 16 { self.lp_t += 1; }
            self.hover = -1;
            let (px, py, pw, ph) = self.start_geom();
            if self.input.x >= px && self.input.x < px + pw && self.input.y >= py && self.input.y < py + ph {
                let by = py + ph - 48;
                if self.input.y >= by && self.input.y < by + 34 {
                    if self.input.x > px + pw - 92 && self.input.x < px + pw - 58 { self.hover = 200; }
                    if self.input.x > px + pw - 46 && self.input.x < px + pw - 12 { self.hover = 201; }
                } else {
                    let (_, n) = self.filtered();
                    let gx = px + 34;
                    let gy = py + 134;
                    let mut i = 0;
                    while i < n {
                        let cx = gx + (i as i32 % 5) * 128;
                        let cy = gy + (i as i32 / 5) * 92;
                        if self.input.x >= cx - 4 && self.input.x < cx + 124
                            && self.input.y >= cy - 6 && self.input.y < cy + 90
                        {
                            self.hover = 100 + i as i32;
                        }
                        i += 1;
                    }
                }
            }
            if self.input.clicked {
                if self.input.y < TB_H {
                    let slot = self.tb_slot_at(self.input.x, self.input.y);
                    self.close_launchpad();
                    self.lp_t = 0;
                    self.search_len = 0;
                    if slot == -4 {
                        self.control_center = true;
                        self.menu = false;
                    }
                } else if self.hover == 200 {
                    self.open_app(AppId::Settings);
                } else if self.hover == 201 {
                    self.close_launchpad();
                    self.lp_t = 0;
                    self.search_len = 0;
                } else if self.hover >= 100 {
                    let (apps, n) = self.filtered();
                    let idx = (self.hover - 100) as usize;
                    if idx < n { self.open_app(apps[idx]); }
                } else {
                    let (px2, py2, pw2, ph2) = self.start_geom();
                    if !(self.input.x >= px2 && self.input.x < px2 + pw2
                        && self.input.y >= py2 && self.input.y < py2 + ph2)
                    {
                        self.close_launchpad();
                        self.lp_t = 0;
                        self.search_len = 0;
                    }
                }
            }
        } else if self.menu {
            if self.input.clicked || self.input.right_clicked {
                if self.input.clicked {
                    let mut pick = 255u8;
                    let rel = self.input.y - self.menu_y - 8;
                    if rel >= 0 {
                        let i = rel / 32;
                        if i < 5 && self.input.x > self.menu_x + 6 && self.input.x < self.menu_x + 196 {
                            pick = i as u8;
                        }
                    }
                    self.menu = false;
                    match pick {
                        0 => { self.open_app(AppId::Terminal); }
                        1 => { self.open_app(AppId::Files); }
                        2 => { self.open_app(AppId::Settings); }
                        3 => { self.open_app(AppId::About); }
                        4 => { action = AppAction::Screenshot; }
                        _ => {}
                    }
                } else {
                    self.menu = false;
                }
            }
        } else {
            self.hover = self.tb_slot_at(self.input.x, self.input.y);
            if self.input.right_clicked {
                if self.hit_window(self.input.x, self.input.y).is_none()
                    && self.input.y >= TB_H && self.input.y < h
                    && self.input.x >= 0 && self.input.x < w
                {
                    let mut mx = self.input.x;
                    let mut my = self.input.y;
                    if mx > w - 200 { mx = w - 200; }
                    if my > h - 196 { my = h - 196; }
                    if my < TB_H + 4 { my = TB_H + 4; }
                    self.menu = true;
                    self.menu_x = mx;
                    self.menu_y = my;
                }
            }
            if self.input.clicked {
                let cc_inside = if self.control_center { self.cc_click() } else { false };
                if self.control_center && !cc_inside && self.tb_slot_at(self.input.x, self.input.y) != -4 {
                    self.control_center = false;
                }
                if cc_inside {
                    // 控制中心按钮已消费本次点击
                } else if self.input.y < TB_H {
                    self.click_taskbar(&mut action);
                } else if let Some(slot) = self.dock_slot_at(self.input.x, self.input.y) {
                    self.click_dock(slot);
                } else if let Some(di) = self.desk_icon_at(self.input.x, self.input.y) {
                    self.desk_sel = di as i32;
                    if self.last_click_idx == di as i32 && self.frame.saturating_sub(self.last_click_frame) < 36 {
                        self.last_click_idx = -1;
                        self.open_app(DESK_ICONS[di]);
                    } else {
                        self.last_click_idx = di as i32;
                        self.last_click_frame = self.frame;
                    }
                } else if let Some(idx) = self.hit_window(self.input.x, self.input.y) {
                    FOCUS = idx;
                    let wins = &mut *core::ptr::addr_of_mut!(WINS);
                    let wx = wins[idx].x;
                    let wy = wins[idx].y;
                    let ww = wins[idx].w;
                    if self.input.y < wy + apps::HEADER_H {
                        if self.input.x > wx + 10 && self.input.x < wx + 34 {
                            action = AppAction::Close;
                        } else if self.input.x > wx + 34 && self.input.x < wx + 58 {
                            if self.wanim[idx] == 0 {
                                self.wanim[idx] = 3;
                                self.wt[idx] = 0;
                            }
                            let mut last = usize::MAX;
                            let mut k = 0;
                            while k < 3 {
                                if wins[k].open && !wins[k].min { last = k; }
                                k += 1;
                            }
                            FOCUS = if last != usize::MAX { last } else { 0 };
                        } else if self.input.x > wx + 58 && self.input.x < wx + 82 {
                            self.toggle_max(idx);
                        } else {
                            self.drag = idx as i32;
                            self.drag_dx = self.input.x - wx;
                            self.drag_dy = self.input.y - wy;
                        }
                    } else {
                        action = apps::click(&mut wins[idx].app, wins[idx].id, self.input.x, self.input.y, wx, wy, ww, wins[idx].h);
                    }
                } else {
                    self.hover = -1;
                    self.desk_sel = -1;
                }
            }
        }

        let mut open_any = false;
        {
            let wins = &*core::ptr::addr_of!(WINS);
            let mut i = 0;
            while i < 3 {
                if wins[i].open && !wins[i].min { open_any = true; }
                i += 1;
            }
        }
        let desktop = !open_any && !self.launchpad;
        while let Some((scan, ch)) = read_key() {
            if crate::ckernel::secret_active(crate::ckernel::SECRET_MATRIX) {
                if scan == 0x10 || scan == 0x01 {
                    let _ = crate::ckernel::secret_disable(crate::ckernel::SECRET_MATRIX);
                }
                continue;
            }
            if desktop {
                let seq: [u16; 4] = [0x23, 0x15, 0x18, 0x1f];
                let pos = self.egg_seq_pos as usize;
                if scan == seq[pos.min(3)] {
                    if pos + 1 >= 4 {
                        let _ = crate::ckernel::secret_toggle(crate::ckernel::SECRET_RAINBOW);
                        self.egg_seq_pos = 0;
                        if !crate::ckernel::secret_active(crate::ckernel::SECRET_RAINBOW) {
                            self.toast("极光光谱已收起");
                        }
                    } else {
                        self.egg_seq_pos += 1;
                    }
                    continue;
                }
                self.egg_seq_pos = if scan == seq[0] { 1 } else { 0 };
            }
            if scan == 0x5b || scan == 0x3b {
                self.launchpad = !self.launchpad;
                self.lp_closing = false;
                self.lp_t = 0;
                self.search_len = 0;
                self.menu = false;
                self.control_center = false;
                continue;
            }
            if scan == 0x3d || scan == 0x0d {
                self.control_center = !self.control_center;
                self.close_launchpad();
                self.menu = false;
                continue;
            }
            if desktop && scan == 0x0b {
                self.launchpad = true;
                self.lp_t = 16;
                self.search_len = 0;
                continue;
            }
            if desktop && scan == 0x11 { self.open_app(AppId::Terminal); continue; }
            if desktop && ch == 13 && self.desk_sel >= 0 {
                let d = self.desk_sel;
                self.desk_sel = -1;
                self.open_app(DESK_ICONS[d as usize]);
                continue;
            }
            if desktop && (scan == 0x48 || scan == 0x50) {
                if scan == 0x48 {
                    if self.desk_sel <= 0 { self.desk_sel = DESK_ICONS.len() as i32 - 1; }
                    else { self.desk_sel -= 1; }
                } else {
                    if self.desk_sel >= DESK_ICONS.len() as i32 - 1 { self.desk_sel = 0; }
                    else { self.desk_sel += 1; }
                }
                continue;
            }
            if desktop && scan == 0x3c {
                action = AppAction::Screenshot;
                continue;
            }
            if scan == 0x3e || (scan == 0x0e && ch == 0) {
                action = AppAction::Close;
                continue;
            }
            if !desktop && scan == 0x0f {
                let wins = &*core::ptr::addr_of!(WINS);
                let mut nxt = FOCUS;
                let mut k = 0;
                while k < 3 {
                    let cand = (FOCUS + k + 1) % 3;
                    if wins[cand].open && !wins[cand].min { nxt = cand; break; }
                    k += 1;
                }
                FOCUS = nxt;
                continue;
            }
            if scan == 0x44 || scan == 0x5d {
                self.menu = true;
                self.menu_x = self.w() / 2 - 95;
                self.menu_y = self.h() / 2 - 90;
                continue;
            }
            if scan == 0x57 && !desktop {
                self.toggle_max(FOCUS);
                continue;
            }
            if self.menu && (scan == 0x01 || (scan == 0x17 && ch == 0)) {
                self.menu = false;
                continue;
            }
            if self.menu && ch >= '1' as u16 && ch <= '5' as u16 {
                let pick = (ch - '1' as u16) as u8;
                self.menu = false;
                match pick {
                    0 => { self.open_app(AppId::Terminal); }
                    1 => { self.open_app(AppId::Files); }
                    2 => { self.open_app(AppId::Settings); }
                    3 => { self.open_app(AppId::About); }
                    4 => { action = AppAction::Screenshot; }
                    _ => {}
                }
                continue;
            }
            if self.launchpad {
                if scan == 0x01 || ch == 27 || (scan == 0x17 && ch == 0) {
                    self.close_launchpad();
                    self.lp_t = 0;
                    self.search_len = 0;
                } else if ch == 13 {
                    let (apps, n) = self.filtered();
                    if n > 0 { self.open_app(apps[0]); }
                } else if scan == 0x08 || ch == 8 {
                    if self.search_len > 0 { self.search_len -= 1; }
                } else if ch >= 32 && ch < 127 && self.search_len < 20 {
                    let c = ch as u8;
                    self.search[self.search_len] = if c >= b'A' && c <= b'Z' { c + 32 } else { c };
                    self.search_len += 1;
                }
            } else {
                let wins = &mut *core::ptr::addr_of_mut!(WINS);
                let mut fi = usize::MAX;
                let mut i = 0;
                while i < 3 {
                    if wins[i].open { fi = i; }
                    i += 1;
                }
                if fi != usize::MAX {
                    let a = apps::key(&mut wins[fi].app, wins[fi].id, scan, ch);
                    if a != AppAction::None { action = a; }
                }
            }
        }

        self.step_anim();
        self.egg_watch();

        match action {
            AppAction::Close => self.request_close(FOCUS),
            AppAction::Screenshot => {
                self.take_screenshot();
                self.shot_flash = 8;
            }
            AppAction::OpenUpdate => {
                let mut found = false;
                let wins = &*core::ptr::addr_of!(WINS);
                let mut i = 0;
                while i < 3 {
                    if wins[i].open && wins[i].id == AppId::Settings { FOCUS = i; found = true; }
                    i += 1;
                }
                if !found { self.open_app(AppId::Settings); }
                let wins = &mut *core::ptr::addr_of_mut!(WINS);
                wins[FOCUS].app.settings.page = 2;
            }
            AppAction::SetWallpaper(i) => self.set_wallpaper(i as usize),
            AppAction::SetResolution(w, h) => {
                crate::display::set_resolution(w as u32, h as u32);
                if let Some(ng) = crate::gfx::set_resolution(w as usize, h as usize, self.g.scale) {
                    *self = Ui::new(ng);
                }
            }
            AppAction::SetScale(s) => {
                crate::display::set_scale(s as u32);
                let ng = crate::gfx::rescale(&self.g, s as u32);
                *self = Ui::new(ng);
            }
            AppAction::OpenApp(id) => self.open_app(id),
            _ => {}
        }

        self.draw();
        if self.shot_flash > 0 {
            self.g.rect(0, 0, w, h, rgb(255, 255, 255), (self.shot_flash * 12) as u8);
            self.shot_flash -= 1;
        }
        self.draw_cursor();
        self.present();
        true
    }

    unsafe fn draw(&self) {
        self.restore_bg();
        self.draw_desk_icons();
        let wins = &*core::ptr::addr_of!(WINS);
        let mut focus = FOCUS;
        if focus >= 3 || !wins[focus].open || wins[focus].min { focus = usize::MAX; }
        let mut i = 0;
        while i < 3 {
            if i != focus { self.draw_window(i, false); }
            i += 1;
        }
        if focus < 3 { self.draw_window(focus, true); }
        self.draw_dock();
        self.draw_taskbar();
if self.control_center { self.draw_cc(); }
        if self.menu {
            self.draw_menu();
        }
        if self.launchpad {
            self.draw_start();
        }
        self.draw_eggs();
    }

    fn toast(&mut self, s: &str) {
        let b = &mut self.egg_toast_text;
        let mut n = 0usize;
        for c in s.bytes() {
            if n + 1 < b.len() {
                b[n] = c;
                n += 1;
            }
        }
        self.egg_toast_len = n;
        self.egg_toast = 150;
    }

    unsafe fn egg_watch(&mut self) {
        let texts = [
            "彩蛋 1/5 · 数字雨",
            "彩蛋 2/5 · 旧日签名",
            "彩蛋 3/5 · 桌面来客",
            "彩蛋 4/5 · 极光光谱",
            "彩蛋 5/5 · 原点",
        ];
        let mut id = 0u32;
        while id < 5 {
            let bit = 1u32 << id;
            let on = crate::ckernel::secret_active(id);
            if on && (self.egg_seen & bit) == 0 {
                self.egg_seen |= bit;
                self.toast(texts[id as usize]);
            } else if !on && (self.egg_seen & bit) != 0 {
                self.egg_seen &= !bit;
            }
            id += 1;
        }
    }

    unsafe fn draw_eggs(&self) {
        let g = &self.g;
        let w = g.w as i32;
        let h = g.h as i32;
        if crate::ckernel::secret_active(crate::ckernel::SECRET_RAINBOW) {
            let cols = [
                rgb(255, 92, 92), rgb(255, 160, 80), rgb(255, 228, 96),
                rgb(104, 226, 132), rgb(88, 196, 255), rgb(128, 132, 255),
                rgb(206, 116, 255),
            ];
            let bw = (w / 7).max(1);
            let mut i = 0;
            while i < 7 {
                g.rect(i * bw, TB_H, bw, 4, cols[i as usize], 220);
                g.rect(i * bw, h - 4, bw, 4, cols[i as usize], 150);
                i += 1;
            }
        }
        if crate::ckernel::secret_active(crate::ckernel::SECRET_CAT) {
            let cx = w - 96;
            let cy = h - 96;
            let wag = ((self.frame / 8) % 2) as i32 * 7;
            g.line(cx + 44, cy + 26, cx + 80, cy + 4 + wag, rgb(238, 160, 70), 255);
            g.line(cx + 44, cy + 30, cx + 78, cy + 10 + wag, rgb(214, 134, 58), 255);
            g.round_rect(cx + 8, cy + 4, 44, 34, 15, rgb(240, 168, 78), 255);
            g.circle(cx - 4, cy - 10, 28, rgb(248, 182, 96), 255);
            g.tri(cx - 26, cy - 18, cx - 14, cy - 48, cx - 4, cy - 20, rgb(248, 182, 96), 255);
            g.tri(cx + 6, cy - 22, cx + 16, cy - 50, cx + 26, cy - 18, rgb(248, 182, 96), 255);
            g.circle(cx - 14, cy - 14, 4, rgb(36, 34, 44), 255);
            g.circle(cx + 6, cy - 14, 4, rgb(36, 34, 44), 255);
            g.tri(cx - 8, cy - 6, cx, cy + 2, cx + 8, cy - 6, rgb(220, 108, 108), 255);
            g.line(cx - 20, cy + 2, cx - 44, cy - 2, rgb(255, 236, 210), 230);
            g.line(cx - 20, cy + 8, cx - 44, cy + 12, rgb(255, 236, 210), 230);
            g.line(cx + 16, cy + 2, cx + 40, cy - 2, rgb(255, 236, 210), 230);
            g.line(cx + 16, cy + 8, cx + 40, cy + 12, rgb(255, 236, 210), 230);
            g.round_rect(cx - 24, cy - 76, 58, 26, 9, rgb(22, 26, 40), 238);
            g.text(cx - 12, cy - 71, "喵", rgb(244, 244, 252), 1);
        }
        if crate::ckernel::secret_active(crate::ckernel::SECRET_MATRIX) {
            g.rect(0, 0, w, h, rgb(2, 10, 4), 236);
            let glyphs = b"01#$%&*+=ABCDEFGH";
            let mut x = 6;
            let mut col = 0u32;
            while x < w {
                let mut seed = self
                    .frame
                    .wrapping_mul(2654435761)
                    .wrapping_add(col.wrapping_mul(40503));
                let len = 4 + (seed % 9);
                let start = ((self.frame.wrapping_mul(9).wrapping_add(seed % 220)) as i32) % (h + 180);
                let mut k = 0u32;
                while k < len {
                    seed = seed.wrapping_mul(1103515245).wrapping_add(12345);
                    let idx = (seed as usize) % glyphs.len();
                    let arr = [glyphs[idx]];
                    let ch = core::str::from_utf8_unchecked(&arr);
                    let y = start - (k as i32) * 15;
                    if y > TB_H && y < h - 24 {
                        let tint = (210i32 - k as i32 * 16).max(40) as u8;
                        g.text(x, y, ch, rgb(40, tint, 110), 1);
                    }
                    k += 1;
                }
                x += 14;
                col += 1;
            }
            g.text_center(w / 2, h - 26, "数字雨 · 按 Q 退出", rgb(90, 255, 150), 1);
        }
        if self.egg_toast > 0 && self.egg_toast_len > 0 {
            let s = core::str::from_utf8_unchecked(&self.egg_toast_text[..self.egg_toast_len]);
            let tw = text_width(s, 1);
            g.round_rect(w / 2 - tw / 2 - 16, TB_H + 12, tw + 32, 30, 9, rgb(18, 22, 34), 242);
            g.round_rect_outline(w / 2 - tw / 2 - 16, TB_H + 12, tw + 32, 30, 9, rgb(120, 200, 255), 70);
            g.text_center(w / 2, TB_H + 20, s, rgb(205, 238, 255), 1);
        }
    }

    unsafe fn draw_menu(&self) {
        let g = &self.g;
        let x = self.menu_x;
        let y = self.menu_y;
        let items = ["打开终端", "文件管理器", "系统设置", "关于 HYWOS", "截取屏幕"];
        let iw = 190i32;
        let ih = 8 + 5 * 32 + 6;
        g.round_rect(x + 3, y + 3, iw, ih, 10, 0x000000, 70);
        g.round_rect(x, y, iw, ih, 10, rgb(22, 26, 38), 246);
        g.round_rect_outline(x, y, iw, ih, 10, rgb(255, 255, 255), 40);
        let mut i = 0;
        while i < 5 {
            let iy = y + 8 + i * 32;
            if self.input.x > x && self.input.x < x + iw && self.input.y >= iy && self.input.y < iy + 30 {
                g.round_rect(x + 6, iy, iw - 12, 30, 7, rgb(64, 120, 210), 150);
            }
            g.text(x + 18, iy + 8, items[i as usize], rgb(230, 238, 250), 1);
            i += 1;
        }
    }
}

static mut WALLPAPER: usize = 0;
const WALLPAPER_FILE: &str = "\\home\\user\\.apps\\wallpaper.kv";

pub fn wallpaper_index() -> usize {
    unsafe { WALLPAPER }
}

unsafe fn load_wallpaper() {
    if let Some(n) = fs::read_file(fs::usr_vol(), WALLPAPER_FILE) {
        let b = fs::rdbuf();
        if n > 0 && b[0] >= b'0' && b[0] <= b'4' {
            WALLPAPER = (b[0] - b'0') as usize;
        }
    }
}

unsafe fn save_wallpaper(idx: usize) {
    let b = [b'0' + (idx % 5) as u8];
    fs::write_file(fs::usr_vol(), WALLPAPER_FILE, &b);
}

fn stars(g: &Gfx, n: u32) {
    let w = g.w as i32;
    let h = g.h as i32;
    let mut seed = 0x2545f491u32;
    let mut i = 0;
    while i < n {
        seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
        let x = (seed % w as u32) as i32;
        seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
        let y = (seed % h as u32) as i32;
        let b = ((seed >> 8) % 50) as u8 + 70;
        g.put(x, y, rgb(b, b, (b as u32 + 50).min(255) as u8), 90);
        i += 1;
    }
}

fn wall_paint(g: &Gfx, idx: usize) {
    let w = g.w as i32;
    let h = g.h as i32;
    match idx % 5 {
        0 => {
            /* Aurora：极光带 + 深空地平线 */
            g.vgrad(0, 0, w, h, rgb(4, 9, 20), rgb(22, 12, 44));
            g.circle(w * 3 / 4, h * 2 / 3, 190, rgb(30, 118, 128), 20);
            g.circle(w * 3 / 4, h * 2 / 3, 130, rgb(52, 168, 168), 16);
            let mut band = 0;
            while band < 5 {
                let base = h / 4 + band * 34;
                let mut x = -220;
                while x < w {
                    let wave = (x / 70 % 3) * 12 - 12;
                    let col = if band % 2 == 0 { rgb(72, 224, 190) } else { rgb(142, 120, 255) };
                    g.line(x, base + wave, x + 190, base - 26 + wave, col, (72 - band * 6) as u8);
                    g.line(x + 18, base + wave + 8, x + 208, base - 18 + wave, col, (44 - band * 4) as u8);
                    x += 190;
                }
                band += 1;
            }
            g.rect(0, h * 5 / 6, w, h / 6, rgb(6, 10, 22), 120);
            stars(g, 90);
            let tw = text_width("HYWOS", 7);
            g.text_a(w / 2 - tw / 2, h / 2 - 54, "HYWOS", rgb(150, 224, 226), 7, 16);
            let sw = text_width("AURORA 2.0", 2);
            g.text_a(w / 2 - sw / 2, h / 2 + 38, "AURORA 2.0", rgb(148, 140, 220), 2, 26);
        }
        1 => {
            /* Nebula：星云 */
            g.vgrad(0, 0, w, h, rgb(10, 6, 24), rgb(52, 18, 66));
            g.circle(w / 4, h / 3, 260, rgb(120, 64, 190), 22);
            g.circle(w / 3, h / 2, 190, rgb(210, 80, 170), 18);
            g.circle(w * 3 / 4, h * 2 / 3, 230, rgb(70, 80, 210), 18);
            stars(g, 140);
            let tw = text_width("NEBULA", 4);
            g.text_a(w / 2 - tw / 2, h - 150, "NEBULA", rgb(220, 190, 255), 4, 38);
        }
        2 => {
            /* Glacier：冰川切面 */
            g.vgrad(0, 0, w, h, rgb(8, 24, 52), rgb(30, 96, 136));
            let mut layer = 0;
            while layer < 4 {
                let base = h * 3 / 5 + layer * 42;
                let col = rgb((20 + layer * 14) as u8, (50 + layer * 16) as u8, (82 + layer * 16) as u8);
                let mut x = -180;
                while x < w {
                    g.tri(x, base + 110, x + 170, base - 90 + layer * 18, x + 360, base + 110, col, 255);
                    x += 210;
                }
                layer += 1;
            }
            g.circle(w * 4 / 5, h / 5, 58, rgb(236, 246, 250), 210);
            g.rect(0, h * 3 / 4, w, h / 4, rgb(12, 34, 62), 100);
        }
        3 => {
            /* Ember：余烬与环日 */
            g.vgrad(0, 0, w, h, rgb(32, 8, 16), rgb(12, 6, 12));
            g.circle(w / 2, h * 2 / 3, 150, rgb(240, 118, 48), 30);
            g.circle(w / 2, h * 2 / 3, 96, rgb(255, 176, 76), 40);
            g.circle(w / 2, h * 2 / 3, 60, rgb(255, 224, 150), 190);
            g.rect(0, h * 4 / 5, w, h / 5, rgb(18, 6, 14), 170);
            let mut i = 0;
            while i < 40 {
                let x = ((i * 211 + 40) % w) as i32;
                let y = ((i * 97 + 30) % (h * 2 / 3)) as i32;
                g.circle(x, y, 2, rgb(255, 190, 120), 60);
                i += 1;
            }
        }
        _ => {
            /* Circuit：电路网格 */
            g.vgrad(0, 0, w, h, rgb(5, 12, 22), rgb(10, 22, 34));
            let mut x = 0;
            while x < w {
                g.line(x, 0, x, h, rgb(44, 160, 160), 10);
                x += 56;
            }
            let mut y = 0;
            while y < h {
                g.line(0, y, w, y, rgb(44, 160, 160), 10);
                y += 56;
            }
            let mut i = 0;
            while i < 26 {
                let x = ((i * 173 + 60) % w) as i32;
                let y = ((i * 107 + 44) % h) as i32;
                g.circle(x, y, 4, rgb(84, 206, 190), 90);
                g.circle(x, y, 2, rgb(180, 255, 242), 200);
                i += 1;
            }
            let tw = text_width("HYWOS", 6);
            g.text_a(w / 2 - tw / 2, h / 2 - 40, "HYWOS", rgb(84, 206, 190), 6, 16);
            let sw = text_width("C/C++ KERNEL · RUST UI", 1);
            g.text_a(w / 2 - sw / 2, h / 2 + 32, "C/C++ KERNEL · RUST UI", rgb(96, 138, 156), 1, 30);
        }
    }
}

pub unsafe fn window_count() -> usize {
    let wins = &*core::ptr::addr_of!(WINS);
    let mut n = 0usize;
    let mut i = 0;
    while i < 3 {
        if wins[i].open { n += 1; }
        i += 1;
    }
    n
}
