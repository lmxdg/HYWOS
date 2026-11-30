use crate::font;
use crate::gfx::{lerp, rgb};

pub const APP_COUNT: usize = 22;
pub const ICON_SRC: usize = 256;
pub const ICON_SIZE: usize = 64;
pub const ICON_BYTES: usize = ICON_SIZE * ICON_SIZE * 4;

#[derive(Clone, Copy, PartialEq, Eq)]
#[repr(u8)]
pub enum AppId {
    Terminal = 0,
    Files = 1,
    Settings = 2,
    Store = 3,
    About = 4,
    Browser = 5,
    Mail = 6,
    Photos = 7,
    Music = 8,
    Calendar = 9,
    Calculator = 10,
    Notes = 11,
    Maps = 12,
    Clock = 13,
    Camera = 14,
    Videos = 15,
    Contacts = 16,
    Weather = 17,
    Messages = 18,
    Security = 19,
    Office = 20,
    AI = 21,
}

impl AppId {
    pub fn from_index(i: usize) -> AppId {
        match i {
            0 => AppId::Terminal,
            1 => AppId::Files,
            2 => AppId::Settings,
            3 => AppId::Store,
            4 => AppId::About,
            5 => AppId::Browser,
            6 => AppId::Mail,
            7 => AppId::Photos,
            8 => AppId::Music,
            9 => AppId::Calendar,
            10 => AppId::Calculator,
            11 => AppId::Notes,
            12 => AppId::Maps,
            13 => AppId::Clock,
            14 => AppId::Camera,
            15 => AppId::Videos,
            16 => AppId::Contacts,
            17 => AppId::Weather,
            18 => AppId::Messages,
            19 => AppId::Security,
            20 => AppId::Office,
            _ => AppId::AI,
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            AppId::Terminal => "终端",
            AppId::Files => "文件",
            AppId::Settings => "设置",
            AppId::Store => "应用商店",
            AppId::About => "关于本机",
            AppId::Browser => "浏览器",
            AppId::Mail => "邮件",
            AppId::Photos => "照片",
            AppId::Music => "音乐",
            AppId::Calendar => "日历",
            AppId::Calculator => "计算器",
            AppId::Notes => "备忘录",
            AppId::Maps => "地图",
            AppId::Clock => "时钟",
            AppId::Camera => "相机",
            AppId::Videos => "视频",
            AppId::Contacts => "通讯录",
            AppId::Weather => "天气",
            AppId::Messages => "信息",
            AppId::Security => "安全中心",
            AppId::Office => "HYWOffice",
            AppId::AI => "AI 助手",
        }
    }

    pub fn id_str(self) -> &'static str {
        match self {
            AppId::Terminal => "terminal",
            AppId::Files => "files",
            AppId::Settings => "settings",
            AppId::Store => "store",
            AppId::About => "about",
            AppId::Browser => "browser",
            AppId::Mail => "mail",
            AppId::Photos => "photos",
            AppId::Music => "music",
            AppId::Calendar => "calendar",
            AppId::Calculator => "calculator",
            AppId::Notes => "notes",
            AppId::Maps => "maps",
            AppId::Clock => "clock",
            AppId::Camera => "camera",
            AppId::Videos => "videos",
            AppId::Contacts => "contacts",
            AppId::Weather => "weather",
            AppId::Messages => "messages",
            AppId::Security => "security",
            AppId::Office => "office",
            AppId::AI => "ai",
        }
    }

    pub fn colors(self) -> (u32, u32) {
        match self {
            AppId::Terminal => (rgb(46, 58, 82), rgb(14, 18, 30)),
            AppId::Files => (rgb(66, 140, 255), rgb(24, 84, 226)),
            AppId::Settings => (rgb(116, 132, 160), rgb(58, 66, 92)),
            AppId::Store => (rgb(70, 172, 255), rgb(10, 90, 226)),
            AppId::About => (rgb(132, 106, 255), rgb(64, 44, 192)),
            AppId::Browser => (rgb(74, 208, 242), rgb(12, 112, 208)),
            AppId::Mail => (rgb(98, 164, 255), rgb(16, 78, 208)),
            AppId::Photos => (rgb(255, 172, 84), rgb(238, 80, 112)),
            AppId::Music => (rgb(255, 104, 152), rgb(186, 24, 112)),
            AppId::Calendar => (rgb(255, 118, 116), rgb(224, 46, 58)),
            AppId::Calculator => (rgb(100, 114, 146), rgb(40, 46, 66)),
            AppId::Notes => (rgb(255, 210, 88), rgb(238, 158, 48)),
            AppId::Maps => (rgb(92, 210, 156), rgb(18, 138, 98)),
            AppId::Clock => (rgb(58, 72, 104), rgb(20, 24, 40)),
            AppId::Camera => (rgb(84, 92, 116), rgb(36, 40, 58)),
            AppId::Videos => (rgb(255, 138, 88), rgb(204, 52, 42)),
            AppId::Contacts => (rgb(112, 194, 255), rgb(32, 96, 208)),
            AppId::Weather => (rgb(104, 180, 255), rgb(28, 94, 210)),
            AppId::Messages => (rgb(90, 224, 138), rgb(18, 144, 70)),
            AppId::Security => (rgb(78, 212, 154), rgb(8, 110, 80)),
            AppId::Office => (rgb(88, 142, 248), rgb(24, 62, 188)),
            AppId::AI => (rgb(160, 118, 255), rgb(70, 40, 196)),
        }
    }
}

static mut ICON64: [[u8; ICON_BYTES]; APP_COUNT] = [[0; ICON_BYTES]; APP_COUNT];
static mut HIC: [u8; ICON_SRC * ICON_SRC * 4] = [0; ICON_SRC * ICON_SRC * 4];
static mut READY: [bool; APP_COUNT] = [false; APP_COUNT];

struct Canvas {
    p: *mut u8,
    w: usize,
    h: usize,
}

impl Canvas {
    fn clear(&self) {
        unsafe {
            let s = core::slice::from_raw_parts_mut(self.p, self.w * self.h * 4);
            let mut i = 0;
            while i < s.len() {
                s[i] = 0;
                i += 1;
            }
        }
    }

    fn blend(&self, x: i32, y: i32, c: u32, a: u8) {
        if a == 0 || x < 0 || y < 0 { return; }
        let ux = x as usize;
        let uy = y as usize;
        if ux >= self.w || uy >= self.h { return; }
        let i = (uy * self.w + ux) * 4;
        let sr = ((c >> 16) & 0xff) as u32;
        let sg = ((c >> 8) & 0xff) as u32;
        let sb = (c & 0xff) as u32;
        let sa = a as u32;
        unsafe {
            let p = self.p.add(i);
            let da = *p.add(3) as u32;
            let oa = sa + da * (255 - sa) / 255;
            if oa == 0 { return; }
            let dr = *p as u32;
            let dg = *p.add(1) as u32;
            let db = *p.add(2) as u32;
            let r = (sr * sa + dr * da * (255 - sa) / 255) / oa;
            let g = (sg * sa + dg * da * (255 - sa) / 255) / oa;
            let b = (sb * sa + db * da * (255 - sa) / 255) / oa;
            *p = r as u8;
            *p.add(1) = g as u8;
            *p.add(2) = b as u8;
            *p.add(3) = oa as u8;
        }
    }

    fn rect(&self, x: i32, y: i32, w: i32, h: i32, c: u32, a: u8) {
        let mut yy = 0;
        while yy < h {
            let mut xx = 0;
            while xx < w {
                self.blend(x + xx, y + yy, c, a);
                xx += 1;
            }
            yy += 1;
        }
    }

    fn vgrad(&self, x: i32, y: i32, w: i32, h: i32, top: u32, bot: u32) {
        let mut i = 0;
        while i < h {
            let t = (i * 255 / if h > 1 { h - 1 } else { 1 }) as u32;
            self.rect(x, y + i, w, 1, lerp(top, bot, t), 255);
            i += 1;
        }
    }

    fn round_rect(&self, x: i32, y: i32, w: i32, h: i32, r: i32, c: u32, a: u8) {
        let r = if r * 2 > w { w / 2 } else { r };
        let r = if r * 2 > h { h / 2 } else { r };
        self.rect(x + r, y, w - 2 * r, h, c, a);
        self.rect(x, y + r, r, h - 2 * r, c, a);
        self.rect(x + w - r, y + r, r, h - 2 * r, c, a);
        let rf = r as f32;
        let mut cy = 0;
        while cy < r {
            let mut cx = 0;
            while cx < r {
                let dx = (r - cx) as f32 - 0.5;
                let dy = (r - cy) as f32 - 0.5;
                let d = crate::gfx::sqrtf(dx * dx + dy * dy);
                let cov = rf + 0.5 - d;
                if cov > 0.0 {
                    let aa = if cov >= 1.0 { a } else { (a as f32 * cov) as u8 };
                    self.blend(x + cx, y + cy, c, aa);
                    self.blend(x + w - 1 - cx, y + cy, c, aa);
                    self.blend(x + cx, y + h - 1 - cy, c, aa);
                    self.blend(x + w - 1 - cx, y + h - 1 - cy, c, aa);
                }
                cx += 1;
            }
            cy += 1;
        }
        let mut ry = 0;
        while ry < r {
            self.blend(x + r, y + ry, c, a);
            self.blend(x + w - r - 1, y + ry, c, a);
            self.blend(x + r, y + h - 1 - ry, c, a);
            self.blend(x + w - r - 1, y + h - 1 - ry, c, a);
            ry += 1;
        }
    }

    fn circle(&self, cx: i32, cy: i32, r: i32, c: u32, a: u8) {
        let r2 = r * r;
        let mut y = -r;
        while y <= r {
            let mut x = -r;
            while x <= r {
                let d2 = x * x + y * y;
                if d2 <= r2 {
                    let cov = ((r2 - d2) as f32 / (2.0 * r as f32)).min(1.0);
                    let aa = if cov >= 1.0 { a } else { (a as f32 * cov) as u8 };
                    self.blend(cx + x, cy + y, c, aa);
                }
                x += 1;
            }
            y += 1;
        }
    }

    fn ring(&self, cx: i32, cy: i32, r: i32, thick: i32, c: u32, a: u8) {
        let ro = r;
        let ri = r - thick;
        let mut y = -ro;
        while y <= ro {
            let mut x = -ro;
            while x <= ro {
                let d2 = x * x + y * y;
                if d2 <= ro * ro && d2 >= ri * ri {
                    self.blend(cx + x, cy + y, c, a);
                }
                x += 1;
            }
            y += 1;
        }
    }

    fn line(&self, x0: i32, y0: i32, x1: i32, y1: i32, c: u32, a: u8) {
        let mut x = x0;
        let mut y = y0;
        let dx = if x1 > x0 { x1 - x0 } else { x0 - x1 };
        let sx = if x0 < x1 { 1 } else { -1 };
        let dy = if y1 > y0 { y0 - y1 } else { y1 - y0 };
        let sy = if y0 < y1 { 1 } else { -1 };
        let mut err = dx + dy;
        loop {
            self.blend(x, y, c, a);
            if x == x1 && y == y1 { break; }
            let e2 = 2 * err;
            if e2 >= dy {
                err += dy;
                x += sx;
            }
            if e2 <= dx {
                err += dx;
                y += sy;
            }
        }
    }

    fn thick_line(&self, x0: i32, y0: i32, x1: i32, y1: i32, w: i32, c: u32, a: u8) {
        let mut i = 0;
        while i < w {
            self.line(x0 + i, y0, x1 + i, y1, c, a);
            i += 1;
        }
    }

    fn big_text(&self, x: i32, y: i32, s: &str, c: u32, scale: i32, alpha: u8) {
        let mut px = x;
        for ch in s.bytes() {
            let idx = if ch >= 32 && ch <= 126 { (ch - 32) as usize } else { 0 };
            let glyph = &font::FONT_16X32[idx * font::FONT_16X32_BPG..(idx + 1) * font::FONT_16X32_BPG];
            let mut gy = 0;
            while gy < 32 {
                let mut gx = 0;
                while gx < 16 {
                    let byte = glyph[gy * 8 + gx / 2];
                    let nib = if gx % 2 == 0 { byte >> 4 } else { byte & 0x0f };
                    if nib > 0 {
                        let a = ((nib as u32 * 17 * alpha as u32) / 255) as u8;
                        self.rect(px + gx as i32 * scale, y + gy as i32 * scale, scale, scale, c, a);
                    }
                    gx += 1;
                }
                gy += 1;
            }
            px += 16 * scale;
        }
    }
}

fn draw_symbol(cv: &Canvas, app: AppId) {
    let w = rgb(255, 255, 255);
    let cx = 128i32;
    let cy = 128i32;
    match app {
        AppId::Terminal => {
            cv.round_rect(58, 66, 140, 124, 16, rgb(6, 10, 18), 205);
            cv.rect(58, 66, 140, 26, rgb(16, 22, 34), 205);
            cv.circle(74, 79, 6, rgb(255, 106, 92), 255);
            cv.circle(94, 79, 6, rgb(255, 190, 82), 255);
            cv.circle(114, 79, 6, rgb(112, 226, 138), 255);
            cv.big_text(80, 106, ">_", w, 5, 245);
        }
        AppId::Files => {
            cv.round_rect(60, 88, 58, 24, 10, w, 235);
            cv.round_rect(58, 102, 140, 88, 14, w, 245);
            cv.rect(58, 102, 140, 16, rgb(214, 230, 252), 255);
            cv.rect(76, 134, 60, 8, rgb(150, 190, 244), 235);
            cv.rect(76, 152, 88, 8, rgb(150, 190, 244), 235);
        }
        AppId::Settings => {
            let mut i = 0;
            while i < 8 {
                let ang = i as f32 * 0.785398 + 0.39;
                let x = cx + (crate::gfx::cosf(ang) * 78.0) as i32;
                let y = cy + (crate::gfx::sinf(ang) * 78.0) as i32;
                cv.round_rect(x - 11, y - 11, 22, 22, 6, w, 240);
                i += 1;
            }
            cv.circle(cx, cy, 56, w, 240);
            cv.circle(cx, cy, 34, rgb(84, 96, 122), 255);
            cv.circle(cx, cy, 18, w, 245);
        }
        AppId::Store => {
            cv.round_rect(74, 106, 108, 88, 16, w, 245);
            cv.ring(cx, 108, 42, 10, w, 240);
            cv.rect(74, 106, 108, 18, rgb(214, 234, 252), 255);
            cv.circle(cx, 150, 10, rgb(30, 104, 226), 255);
        }
        AppId::About => {
            cv.circle(cx, cy, 70, w, 70);
            cv.ring(cx, cy, 62, 12, w, 245);
            cv.circle(cx, 92, 12, w, 245);
            cv.rect(cx - 10, 116, 20, 58, w, 245);
        }
        AppId::Browser => {
            cv.circle(cx, cy, 74, w, 60);
            cv.ring(cx, cy, 70, 9, w, 245);
            cv.line(cx - 70, cy, cx + 70, cy, w, 220);
            cv.ring(cx, cy, 34, 5, w, 200);
            cv.rect(cx - 10, cy - 68, 20, 136, w, 180);
        }
        AppId::Mail => {
            cv.round_rect(62, 96, 132, 84, 12, w, 245);
            cv.rect(62, 96, 132, 14, rgb(214, 230, 252), 255);
            cv.thick_line(72, 104, cx, cy + 4, 6, rgb(120, 158, 226), 255);
            cv.thick_line(cx, cy + 4, 184, 104, 6, rgb(120, 158, 226), 255);
        }
        AppId::Photos => {
            cv.round_rect(62, 92, 132, 92, 16, w, 235);
            cv.tri_shape(74, 172, 122, 112, 164, 172, rgb(120, 190, 246), 255);
            cv.tri_shape(128, 172, 166, 126, 196, 172, rgb(88, 156, 226), 235);
            cv.circle(158, 106, 20, rgb(255, 236, 150), 255);
        }
        AppId::Music => {
            cv.rect(142, 66, 14, 104, w, 245);
            cv.tri_shape(142, 66, 196, 54, 196, 90, w, 245);
            cv.circle(126, 168, 30, w, 245);
            cv.circle(180, 158, 24, w, 235);
        }
        AppId::Calendar => {
            cv.round_rect(66, 88, 124, 106, 14, w, 245);
            cv.rect(66, 88, 124, 26, rgb(236, 84, 84), 255);
            cv.circle(96, 84, 8, rgb(210, 60, 62), 255);
            cv.circle(160, 84, 8, rgb(210, 60, 62), 255);
            cv.rect(84, 126, 88, 8, rgb(150, 158, 176), 240);
            cv.rect(84, 146, 62, 8, rgb(150, 158, 176), 240);
            cv.rect(84, 166, 76, 8, rgb(150, 158, 176), 240);
        }
        AppId::Calculator => {
            cv.round_rect(72, 74, 112, 116, 16, w, 245);
            cv.round_rect(88, 88, 80, 26, 6, rgb(48, 56, 76), 255);
            let mut r = 0;
            while r < 3 {
                let mut c = 0;
                while c < 3 {
                    cv.round_rect(88 + c * 28, 128 + r * 20, 20, 12, 5, rgb(116, 128, 152), 255);
                    c += 1;
                }
                r += 1;
            }
        }
        AppId::Notes => {
            cv.round_rect(72, 78, 112, 112, 12, w, 245);
            cv.rect(72, 78, 112, 14, rgb(244, 188, 56), 255);
            let mut i = 0;
            while i < 4 {
                cv.rect(90, 108 + i * 20, 76 - i * 10, 6, rgb(198, 204, 216), 240);
                i += 1;
            }
        }
        AppId::Maps => {
            cv.line(66, 174, 108, 96, w, 235);
            cv.line(108, 96, 150, 142, w, 235);
            cv.line(150, 142, 194, 84, w, 235);
            cv.circle(152, 94, 26, w, 90);
            cv.ring(152, 94, 22, 8, w, 245);
            cv.circle(152, 94, 9, rgb(232, 72, 72), 255);
        }
        AppId::Clock => {
            cv.circle(cx, cy, 78, rgb(244, 248, 252), 245);
            cv.ring(cx, cy, 78, 8, rgb(232, 238, 248), 245);
            cv.line(cx, cy, cx, cy - 46, rgb(44, 50, 66), 255);
            cv.thick_line(cx, cy, cx + 40, cy + 14, 6, rgb(44, 50, 66), 255);
            cv.circle(cx, cy, 8, rgb(232, 74, 62), 255);
        }
        AppId::Camera => {
            cv.round_rect(60, 96, 136, 88, 18, rgb(34, 40, 54), 245);
            cv.round_rect(96, 80, 44, 20, 8, rgb(34, 40, 54), 245);
            cv.circle(cx, 140, 36, rgb(14, 18, 28), 255);
            cv.ring(cx, 140, 28, 9, rgb(112, 194, 255), 255);
            cv.circle(cx - 8, 130, 9, rgb(236, 248, 255), 200);
            cv.circle(174, 108, 6, rgb(255, 214, 96), 255);
        }
        AppId::Videos => {
            cv.circle(cx, cy, 74, w, 225);
            cv.ring(cx, cy, 74, 8, w, 130);
            cv.tri_shape(cx - 20, cy - 36, cx - 20, cy + 36, cx + 44, cy, rgb(210, 62, 52), 255);
        }
        AppId::Contacts => {
            cv.circle(cx, 106, 32, w, 240);
            cv.circle(cx, 184, 58, w, 240);
            cv.rect(cx - 58, 190, 116, 22, rgb(64, 132, 224), 255);
        }
        AppId::Weather => {
            cv.circle(104, 102, 40, rgb(255, 216, 96), 255);
            cv.circle(148, 148, 36, w, 245);
            cv.circle(186, 152, 27, w, 245);
            cv.round_rect(114, 146, 100, 42, 21, w, 245);
            cv.circle(96, 160, 24, w, 235);
            cv.round_rect(80, 150, 90, 38, 19, w, 235);
        }
        AppId::Messages => {
            cv.round_rect(64, 80, 128, 92, 30, w, 240);
            cv.tri_shape(100, 166, 100, 200, 144, 168, w, 240);
            cv.circle(102, 126, 9, rgb(32, 162, 74), 255);
            cv.circle(128, 126, 9, rgb(32, 162, 74), 255);
            cv.circle(154, 126, 9, rgb(32, 162, 74), 255);
        }
        AppId::Security => {
            cv.round_rect(86, 62, 84, 96, 30, w, 250);
            cv.round_rect(86, 108, 84, 58, 22, w, 250);
            cv.tri_shape(86, 148, 170, 148, 128, 210, w, 250);
            cv.thick_line(102, 124, 122, 148, 9, rgb(20, 104, 76), 255);
            cv.thick_line(122, 148, 158, 98, 9, rgb(20, 104, 76), 255);
            cv.round_rect(120, 100, 16, 26, 8, rgb(150, 170, 200), 235);
        }
        AppId::Office => {
            cv.round_rect(68, 52, 116, 152, 14, w, 245);
            cv.tri_shape(142, 52, 184, 94, 142, 94, rgb(204, 220, 246), 255);
            cv.round_rect(86, 108, 80, 12, 6, rgb(40, 104, 218), 240);
            cv.round_rect(86, 134, 72, 9, 4, rgb(124, 142, 172), 235);
            cv.round_rect(86, 154, 84, 9, 4, rgb(124, 142, 172), 235);
            cv.round_rect(86, 174, 60, 9, 4, rgb(124, 142, 172), 235);
        }
        AppId::AI => {
            cv.circle(cx, cy, 70, w, 85);
            cv.tri_shape(cx, 76, cx + 15, cy - 14, cx + 50, cy, w, 240);
            cv.tri_shape(cx, 180, cx + 15, cy + 14, cx + 50, cy, w, 240);
            cv.tri_shape(cx, 76, cx - 15, cy - 14, cx - 50, cy, w, 240);
            cv.tri_shape(cx, 180, cx - 15, cy + 14, cx - 50, cy, w, 240);
            cv.circle(cx, cy, 18, w, 255);
        }
    }
}

trait TriShape {
    fn tri_shape(&self, ax: i32, ay: i32, bx: i32, by: i32, cx: i32, cy: i32, c: u32, a: u8);
}

impl TriShape for Canvas {
    fn tri_shape(&self, ax: i32, ay: i32, bx: i32, by: i32, cx: i32, cy: i32, c: u32, a: u8) {
        let minx = ax.min(bx).min(cx);
        let maxx = ax.max(bx).max(cx);
        let miny = ay.min(by).min(cy);
        let maxy = ay.max(by).max(cy);
        let mut y = miny;
        while y <= maxy {
            let mut x = minx;
            while x <= maxx {
                let d1 = (x - bx) * (ay - by) - (ax - bx) * (y - by);
                let d2 = (x - cx) * (by - cy) - (bx - cx) * (y - cy);
                let d3 = (x - ax) * (cy - ay) - (cx - ax) * (y - ay);
                let neg = d1 < 0 || d2 < 0 || d3 < 0;
                let pos = d1 > 0 || d2 > 0 || d3 > 0;
                if !(neg && pos) {
                    self.blend(x, y, c, a);
                }
                x += 1;
            }
            y += 1;
        }
    }
}

unsafe fn build(app: AppId) {
    let hic = &mut *core::ptr::addr_of_mut!(HIC);
    let cv = Canvas { p: hic.as_mut_ptr(), w: ICON_SRC, h: ICON_SRC };
    cv.clear();
    let (top, bot) = app.colors();
    cv.round_rect(20, 20, 216, 216, 64, bot, 255);
    cv.round_rect(24, 20, 208, 212, 62, top, 255);
    cv.vgrad(28, 24, 200, 204, top, bot);
    cv.round_rect(38, 30, 180, 70, 46, rgb(255, 255, 255), 38);
    cv.round_rect(20, 176, 216, 60, 64, bot, 46);
    draw_symbol(&cv, app);
    let cache = &mut *core::ptr::addr_of_mut!(ICON64);
    let out = &mut cache[app as usize];
    let mut ty = 0;
    while ty < ICON_SIZE {
        let mut tx = 0;
        while tx < ICON_SIZE {
            let mut sa: u32 = 0;
            let mut sr: u32 = 0;
            let mut sg: u32 = 0;
            let mut sb: u32 = 0;
            let mut sy = 0;
            while sy < 4 {
                let mut sx = 0;
                while sx < 4 {
                    let px = tx * 4 + sx;
                    let py = ty * 4 + sy;
                    let i = (py * ICON_SRC + px) * 4;
                    let a = hic[i + 3] as u32;
                    sa += a;
                    sr += hic[i] as u32 * a;
                    sg += hic[i + 1] as u32 * a;
                    sb += hic[i + 2] as u32 * a;
                    sx += 1;
                }
                sy += 1;
            }
            let o = (ty * ICON_SIZE + tx) * 4;
            if sa > 0 {
                out[o] = (sr / sa) as u8;
                out[o + 1] = (sg / sa) as u8;
                out[o + 2] = (sb / sa) as u8;
                out[o + 3] = (sa / 16) as u8;
            } else {
                out[o] = 0;
                out[o + 1] = 0;
                out[o + 2] = 0;
                out[o + 3] = 0;
            }
            tx += 1;
        }
        ty += 1;
    }
}

pub unsafe fn icon(app: AppId) -> &'static [u8] {
    let i = app as usize;
    let ready = &mut *core::ptr::addr_of_mut!(READY);
    if !ready[i] {
        build(app);
        ready[i] = true;
    }
    let base = core::ptr::addr_of!(ICON64) as *const u8;
    core::slice::from_raw_parts(base.add(i * ICON_BYTES), ICON_BYTES)
}

pub unsafe fn preload() {
    let mut i = 0;
    while i < APP_COUNT {
        let _ = icon(AppId::from_index(i));
        i += 1;
    }
}