#![allow(dead_code)]

//! C/C++ 内核的 Rust FFI 绑定（1.2.9）。
//!
//! 架构、内存、调度、系统调用、驱动总线与诊断全部在 `kernel/` 中由 C/C++ 实现。
//! 这里只做薄封装；Rust 侧保留桌面、窗口与应用。所有导出函数使用 `ms_abi`，
//! 因此统一用 `extern "efiapi"` 声明。

use core::ffi::{c_char, CStr};

pub const SUB_KERNEL: usize = 0;
pub const SUB_VIDEO: usize = 1;
pub const SUB_INPUT: usize = 2;
pub const SUB_STORAGE: usize = 3;
pub const SUB_NETWORK: usize = 4;
pub const SUB_AUDIO: usize = 5;
pub const SUB_UI: usize = 6;
pub const SUB_RING3: usize = 7;
pub const SUB_UPDATES: usize = 8;

pub const ST_DOWN: u8 = 0;
pub const ST_DEGRADED: u8 = 1;
pub const ST_READY: u8 = 2;

pub const TASK_READY: i32 = 1;
pub const TASK_RUNNING: i32 = 2;
pub const TASK_BLOCKED: i32 = 3;

pub const SECRET_MATRIX: u32 = 0;
pub const SECRET_ASCII: u32 = 1;
pub const SECRET_CAT: u32 = 2;
pub const SECRET_RAINBOW: u32 = 3;
pub const SECRET_ORIGIN: u32 = 4;

#[repr(C)]
#[derive(Clone, Copy)]
pub struct HeapStats {
    pub total: u64,
    pub used: u64,
    pub free_bytes: u64,
    pub peak: u64,
    pub allocs: u64,
    pub frees: u64,
}

pub type SyscallFn =
    unsafe extern "efiapi" fn(u64, u64, u64, *mut u64) -> i64;

extern "efiapi" {
    fn hyw_kernel_init();
    fn hyw_kernel_kind() -> *const c_char;
    fn hyw_kernel_arch() -> *const c_char;
    fn hyw_kernel_version() -> *const c_char;
    fn hyw_kernel_caps() -> u32;

    fn hyw_subsys_count() -> u32;
    fn hyw_subsys_name(index: u32) -> *const c_char;
    fn hyw_subsys_detail(index: u32) -> *const c_char;
    fn hyw_subsys_state(index: u32) -> i32;
    fn hyw_subsys_ready() -> u32;
    fn hyw_subsys_active() -> u32;
    fn hyw_subsys_set(index: u32, state: i32, detail: *const c_char);
    fn hyw_subsys_register(name: *const c_char, detail: *const c_char) -> i32;

    fn hyw_kernel_ticks() -> u64;
    fn hyw_kernel_tick();

    fn hyw_uptime_ms() -> u64;
    fn hyw_uptime_sec() -> u64;
    fn hyw_tsc_hz() -> u64;
    fn hyw_serial_write_n(s: *const u8, n: u64);
    fn hyw_arch_cpu_vendor(out: *mut u8, cap: u32) -> u32;
    fn hyw_arch_idt_get(out10: *mut u8);
    fn hyw_arch_idt_set(in10: *const u8);
    fn hyw_arch_idt_set_gate(
        idt: *mut u8,
        vec: u32,
        handler: u64,
        sel: u16,
        attr: u8,
    );
    fn hyw_arch_cr3() -> u64;
    fn hyw_arch_cr4() -> u64;
    fn hyw_arch_set_cr3(v: u64);
    fn hyw_arch_set_cr4(v: u64);
    fn hyw_arch_halt();

    fn hyw_kmalloc(size: u64) -> *mut u8;
    fn hyw_kcalloc(n: u64, size: u64) -> *mut u8;
    fn hyw_kfree(p: *mut u8);
    fn hyw_heap_stats(out: *mut HeapStats);

    fn hyw_task_register(name: *const c_char, prio: u32) -> i32;
    fn hyw_task_set_state(id: i32, state: i32);
    fn hyw_task_yield() -> i32;
    fn hyw_task_count() -> u32;
    fn hyw_task_switches() -> u32;
    fn hyw_task_name(index: u32) -> *const c_char;
    fn hyw_task_state(index: u32) -> i32;
    fn hyw_task_prio(index: u32) -> u32;
    fn hyw_task_switch_of(index: u32) -> u64;

    fn hyw_syscall_register(num: u32, name: *const c_char, f: SyscallFn) -> i32;
    fn hyw_syscall_dispatch(num: u32, a1: u64, a2: u64, a3: u64, out: *mut u64) -> i64;
    fn hyw_syscall_count() -> u32;
    fn hyw_syscall_name(index: u32) -> *const c_char;
    fn hyw_syscall_calls(index: u32) -> u64;
    fn hyw_syscall_total() -> u64;

    fn hyw_secret_count() -> u32;
    fn hyw_secret_enable(id: u32) -> i32;
    fn hyw_secret_disable(id: u32) -> i32;
    fn hyw_secret_toggle(id: u32) -> i32;
    fn hyw_secret_active(id: u32) -> i32;
    fn hyw_secret_active_count() -> u32;
    fn hyw_secret_unlocks() -> u32;

    fn hyw_driver_count() -> u32;
    fn hyw_driver_bound() -> u32;
    fn hyw_driver_builtin() -> u32;
    fn hyw_driver_module() -> u32;
    fn hyw_driver_name(index: u32) -> *const c_char;
    fn hyw_driver_bus(index: u32) -> i32;
    fn hyw_driver_kind(index: u32) -> i32;
    fn hyw_driver_is_bound(index: u32) -> i32;
    fn hyw_driver_bind_all() -> u32;
    fn hyw_driver_unbind_all() -> u32;

    fn hyw_selftest() -> i32;
    fn hyw_kernel_diag();
    fn hyw_kernel_panic(msg: *const c_char);
}

unsafe fn as_str(p: *const c_char) -> &'static str {
    if p.is_null() {
        return "";
    }
    match CStr::from_ptr(p).to_str() {
        Ok(s) => s,
        Err(_) => "",
    }
}

/// `hyw_subsys_set` / `hyw_task_register` 需要以 NUL 结尾的 C 字符串。
static mut DETAIL_BUF: [u8; 128] = [0; 128];
static mut PANIC_BUF: [u8; 256] = [0; 256];

unsafe fn cstr_buf(dst: *mut u8, cap: usize, s: &str) -> *const c_char {
    let mut n = 0usize;
    let bytes = s.as_bytes();
    while n < bytes.len() && n + 1 < cap {
        *dst.add(n) = bytes[n];
        n += 1;
    }
    *dst.add(n) = 0;
    dst as *const c_char
}

pub fn init() {
    unsafe {
        hyw_kernel_init();
    }
}

pub fn kind() -> &'static str {
    unsafe { as_str(hyw_kernel_kind()) }
}

pub fn arch() -> &'static str {
    unsafe { as_str(hyw_kernel_arch()) }
}

pub fn version() -> &'static str {
    unsafe { as_str(hyw_kernel_version()) }
}

pub fn caps() -> u32 {
    unsafe { hyw_kernel_caps() }
}

pub fn subsys_count() -> usize {
    unsafe { hyw_subsys_count() as usize }
}

pub fn subsys_name(i: usize) -> &'static str {
    unsafe { as_str(hyw_subsys_name(i as u32)) }
}

pub fn subsys_detail(i: usize) -> &'static str {
    unsafe { as_str(hyw_subsys_detail(i as u32)) }
}

pub fn subsys_state(i: usize) -> u8 {
    unsafe {
        match hyw_subsys_state(i as u32) {
            2 => ST_READY,
            1 => ST_DEGRADED,
            _ => ST_DOWN,
        }
    }
}

pub fn ready() -> usize {
    unsafe { hyw_subsys_ready() as usize }
}

pub fn active() -> usize {
    unsafe { hyw_subsys_active() as usize }
}

pub fn set_state(i: usize, state: u8, detail: &str) {
    unsafe {
        let buf = &mut *core::ptr::addr_of_mut!(DETAIL_BUF);
        let p = cstr_buf(buf.as_mut_ptr(), buf.len(), detail);
        hyw_subsys_set(i as u32, state as i32, p);
    }
}

pub fn ticks() -> u64 {
    unsafe { hyw_kernel_ticks() }
}

pub fn tick() {
    unsafe {
        hyw_kernel_tick();
    }
}

pub fn uptime_ms() -> u64 {
    unsafe { hyw_uptime_ms() }
}

pub fn uptime_sec() -> u64 {
    unsafe { hyw_uptime_sec() }
}

pub fn tsc_hz() -> u64 {
    unsafe { hyw_tsc_hz() }
}

pub fn serial_write(s: &str) {
    unsafe {
        hyw_serial_write_n(s.as_ptr(), s.len() as u64);
    }
}

pub fn serial_u64(v: u64) {
    let mut b = [0u8; 24];
    let mut n = 0usize;
    let mut x = v;
    if x == 0 {
        serial_write("0");
        return;
    }
    while x > 0 && n < 23 {
        b[n] = b'0' + (x % 10) as u8;
        x /= 10;
        n += 1;
    }
    let mut out = [0u8; 24];
    let mut i = 0;
    while i < n {
        out[i] = b[n - 1 - i];
        i += 1;
    }
    unsafe {
        serial_write(core::str::from_utf8_unchecked(&out[..n]));
    }
}

static mut VENDOR_BUF: [u8; 16] = [0; 16];

pub fn cpu_vendor() -> &'static str {
    unsafe {
        let b = &mut *core::ptr::addr_of_mut!(VENDOR_BUF);
        let n = hyw_arch_cpu_vendor(b.as_mut_ptr(), b.len() as u32) as usize;
        core::str::from_utf8_unchecked(&b[..n.min(b.len())])
    }
}

pub fn idt_get(out: &mut [u8; 10]) {
    unsafe { hyw_arch_idt_get(out.as_mut_ptr()) }
}

pub fn idt_set(in10: &[u8; 10]) {
    unsafe { hyw_arch_idt_set(in10.as_ptr()) }
}

pub fn idt_set_gate(idt: &mut [u8], vec: usize, handler: u64, sel: u16, attr: u8) {
    unsafe {
        hyw_arch_idt_set_gate(idt.as_mut_ptr(), vec as u32, handler, sel, attr);
    }
}

pub fn cr3() -> u64 {
    unsafe { hyw_arch_cr3() }
}

pub fn cr4() -> u64 {
    unsafe { hyw_arch_cr4() }
}

pub fn set_cr3(v: u64) {
    unsafe { hyw_arch_set_cr3(v) }
}

pub fn set_cr4(v: u64) {
    unsafe { hyw_arch_set_cr4(v) }
}

pub fn halt() -> ! {
    unsafe {
        hyw_arch_halt();
    }
    loop {}
}

pub fn kmalloc(size: usize) -> *mut u8 {
    unsafe { hyw_kmalloc(size as u64) }
}

pub fn kcalloc(n: usize, size: usize) -> *mut u8 {
    unsafe { hyw_kcalloc(n as u64, size as u64) }
}

pub fn kfree(p: *mut u8) {
    unsafe { hyw_kfree(p) }
}

pub fn heap_stats() -> HeapStats {
    let mut s = HeapStats {
        total: 0,
        used: 0,
        free_bytes: 0,
        peak: 0,
        allocs: 0,
        frees: 0,
    };
    unsafe { hyw_heap_stats(&mut s) }
    s
}

pub fn task_register(name: &str, prio: u32) -> i32 {
    unsafe {
        let buf = &mut *core::ptr::addr_of_mut!(DETAIL_BUF);
        let p = cstr_buf(buf.as_mut_ptr(), buf.len(), name);
        hyw_task_register(p, prio)
    }
}

pub fn task_set_state(id: i32, state: i32) {
    unsafe { hyw_task_set_state(id, state) }
}

pub fn task_yield() -> i32 {
    unsafe { hyw_task_yield() }
}

pub fn task_count() -> usize {
    unsafe { hyw_task_count() as usize }
}

pub fn task_switches() -> u32 {
    unsafe { hyw_task_switches() }
}

pub fn task_name(i: usize) -> &'static str {
    unsafe { as_str(hyw_task_name(i as u32)) }
}

pub fn task_state(i: usize) -> i32 {
    unsafe { hyw_task_state(i as u32) }
}

pub fn task_prio(i: usize) -> u32 {
    unsafe { hyw_task_prio(i as u32) }
}

pub fn task_switch_of(i: usize) -> u64 {
    unsafe { hyw_task_switch_of(i as u32) }
}

pub fn syscall_register(num: u32, name: &str, f: SyscallFn) -> i32 {
    unsafe {
        let buf = &mut *core::ptr::addr_of_mut!(DETAIL_BUF);
        let p = cstr_buf(buf.as_mut_ptr(), buf.len(), name);
        hyw_syscall_register(num, p, f)
    }
}

pub fn syscall_dispatch(num: u32, a1: u64, a2: u64, a3: u64) -> (i64, u64) {
    let mut out = 0u64;
    let r = unsafe { hyw_syscall_dispatch(num, a1, a2, a3, &mut out) };
    (r, out)
}

pub fn syscall_count() -> usize {
    unsafe { hyw_syscall_count() as usize }
}

pub fn syscall_name(i: usize) -> &'static str {
    unsafe { as_str(hyw_syscall_name(i as u32)) }
}

pub fn syscall_calls(i: usize) -> u64 {
    unsafe { hyw_syscall_calls(i as u32) }
}

pub fn syscall_total() -> u64 {
    unsafe { hyw_syscall_total() }
}

pub fn secret_enable(id: u32) -> i32 {
    unsafe { hyw_secret_enable(id) }
}

pub fn secret_disable(id: u32) -> i32 {
    unsafe { hyw_secret_disable(id) }
}

pub fn secret_toggle(id: u32) -> i32 {
    unsafe { hyw_secret_toggle(id) }
}

pub fn secret_active(id: u32) -> bool {
    unsafe { hyw_secret_active(id) != 0 }
}

pub fn secret_count() -> usize {
    unsafe { hyw_secret_count() as usize }
}

pub fn secret_active_count() -> usize {
    unsafe { hyw_secret_active_count() as usize }
}

pub fn secret_unlocks() -> usize {
    unsafe { hyw_secret_unlocks() as usize }
}

pub fn driver_count() -> usize {
    unsafe { hyw_driver_count() as usize }
}

pub fn driver_bound() -> usize {
    unsafe { hyw_driver_bound() as usize }
}

pub fn driver_builtin() -> usize {
    unsafe { hyw_driver_builtin() as usize }
}

pub fn driver_module() -> usize {
    unsafe { hyw_driver_module() as usize }
}

pub fn driver_name(i: usize) -> &'static str {
    unsafe { as_str(hyw_driver_name(i as u32)) }
}

pub fn driver_bus(i: usize) -> i32 {
    unsafe { hyw_driver_bus(i as u32) }
}

pub fn driver_kind(i: usize) -> i32 {
    unsafe { hyw_driver_kind(i as u32) }
}

pub fn driver_is_bound(i: usize) -> bool {
    unsafe { hyw_driver_is_bound(i as u32) != 0 }
}

pub fn driver_bind_all() -> usize {
    unsafe { hyw_driver_bind_all() as usize }
}

pub fn driver_unbind_all() -> usize {
    unsafe { hyw_driver_unbind_all() as usize }
}

pub fn selftest() -> i32 {
    unsafe { hyw_selftest() }
}

pub fn diag() {
    unsafe { hyw_kernel_diag() }
}

pub fn panic(msg: &str) -> ! {
    unsafe {
        let buf = &mut *core::ptr::addr_of_mut!(PANIC_BUF);
        let p = cstr_buf(buf.as_mut_ptr(), buf.len(), msg);
        hyw_kernel_panic(p);
        hyw_arch_halt();
    }
    loop {}
}

pub fn bus_name(bus: i32) -> &'static str {
    match bus {
        1 => "PCI",
        2 => "USB",
        3 => "VIRTIO",
        4 => "PS/2",
        5 => "PLATFORM",
        _ => "NONE",
    }
}

pub fn kind_name(kind: i32) -> &'static str {
    if kind == 1 {
        "module"
    } else {
        "builtin"
    }
}

pub fn task_state_name(state: i32) -> &'static str {
    match state {
        1 => "就绪",
        2 => "运行",
        3 => "阻塞",
        _ => "空闲",
    }
}