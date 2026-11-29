#![no_std]
#![no_main]

mod anim;
mod auth;
mod apps;
mod audio;
mod cjk;
mod diskfmt;
mod input;
mod installer;
mod logo;
mod net;
mod netstack;
mod port;
mod power;
mod display;
mod ps2;
mod ckernel;
mod kernel;
mod ring3;
mod updater;
mod usbhid;
mod version;
mod video;
mod efi;
mod font;
mod fs;
mod gfx;
mod http;
mod hw;
mod icon;
mod ui;

use core::panic::PanicInfo;
use efi::*;
use gfx::{rgb, Gfx};

#[export_name = "efi_main"]
pub extern "efiapi" fn efi_main(image: Handle, systab: *mut SystemTable) -> Status {
    unsafe {
        ST = systab;
        if ST.is_null() {
            return 1;
        }
        BS = (*ST).boot_services;
        installer::set_image(image);
        debug_print("HYWOS 1.2.9 (x86_64 UEFI, C/C++ kernel + Rust UI, e1000 + DHCP/DNS)");
        let _ = version::VERSION;
        hw::firmware_vendor();
        hw::cache_time();
        debug_print("Firmware detected");
        bs_stall(60_000);

        let gop = Gfx::init();
        let g = video::probe(gop);
        if !g.ok {
            debug_print("FATAL: no usable graphics device");
            loop { bs_stall(1_000_000); }
        }
        debug_print("[stage] gfx ok");
        g.clear(rgb(0, 0, 0));
        debug_print("[stage] clear ok");

        let vols = fs::fs_init();
        serial_print("[fs] volumes");
        serial_u32(vols as u32);
        debug_print("[stage] fs init done");
        let mut vk = 0;
        while vk < vols {
            serial_print("[fs] probe vol");
            serial_u32(vk as u32);
            serial_print(if fs::exists_vol(vk, "\\HYWOS\\CD") { "cd=1" } else { "cd=0" });
            serial_print(if fs::exists_vol(vk, "\\EFI\\BOOT\\BOOTX64.EFI") { "efi=1" } else { "efi=0" });
            vk += 1;
        }
        if fs::is_install_media() {
            debug_print("[stage] install media detected");
            installer::run(&g);
        }
        fs::init_home();
        debug_print("[stage] home ready");

        let mut boot = anim::BootAnim::new(&g);
        debug_print("[stage] boot anim begin");
        let mut next_report = 0u32;
        loop {
            if boot.frame() >= next_report {
                debug_print("[stage] anim frame");
                next_report += 8;
            }
            if boot.step(&g) {
                break;
            }
            bs_stall(34_000);
        }
        debug_print("[stage] boot anim done");

        g.clear(rgb(4, 5, 10));
        g.text_center(g.w as i32 / 2, g.h as i32 / 2 - 16, "HYWOS", rgb(230, 242, 255), 3);
        debug_print("[stage] icon preload begin");
        icon::preload();
        debug_print("[stage] icon preload done");

        hw::acpi_probe();
        hw::pci_probe();
        debug_print("[stage] acpi done");
        if net::init() {
            debug_print("[net] e1000 driver bound");
            netstack::ensure();
            if netstack::has_lease() {
                debug_print("[net] DHCP lease acquired");
            } else {
                debug_print("[net] DHCP unavailable");
            }
        } else {
            debug_print("[net] e1000 not found");
        }
        input::init();
        hw::pointer_init();
        let fw_kbd = !(*ST).con_in.is_null();
        if !input::absolute_pointer() && !hw::pointer_present() {
            if ps2::init_mouse() {
                debug_print("[input] PS/2 mouse ready");
            } else {
                debug_print("[input] PS/2 mouse unavailable");
            }
        }
        let kbd_ok = ps2::init_keyboard();
        ps2::keyboard_from_firmware(fw_kbd);
        if !fw_kbd {
            ps2::keyboard_takeover();
        }
        if kbd_ok {
            debug_print("[input] PS/2 keyboard standby");
        }
        let need_mouse = !input::absolute_pointer() && !hw::pointer_present() && !ps2::mouse_ok();
        if need_mouse || !fw_kbd {
            if usbhid::init(!fw_kbd, need_mouse) {
                debug_print("[input] USB HID ready");
            }
        }
        serial_print("[input] firmware input kept in control");
        audio::init();
        crate::display::load();
        let g = crate::gfx::apply_display(g);
        kernel::init();
        debug_print("[stage] pointer done");
        hw::cache_time();
        debug_print("[stage] rtc cached");
        debug_print("filesystem volumes mounted");
        debug_print("ACPI MADT parsed");
        if hw::pointer_present() {
            debug_print("simple pointer ready");
        }
        let _ = vols;

        debug_print("[stage] ui begin");
        crate::auth::unlock(&g);
        kernel::ui_ready();
        let mut ui = ui::Ui::new(g);
        audio::chime();
        debug_print("[stage] ui loop");
        loop {
            ui.tick();
            kernel::yield_now();
            bs_stall(3_000);
        }
    }
}

struct SerialSink;

impl core::fmt::Write for SerialSink {
    fn write_str(&mut self, s: &str) -> core::fmt::Result {
        serial_print(s);
        Ok(())
    }
}

#[panic_handler]
fn panic(info: &PanicInfo) -> ! {
    use core::fmt::Write;
    serial_print("!!! HYWOS kernel panic !!!");
    let mut sink = SerialSink;
    let _ = write!(&mut sink, "{}", info);
    ckernel::panic("Rust panic; see serial log");
}