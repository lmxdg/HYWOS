#![allow(dead_code)]

//! 内核前端（1.3.0）。
//!
//! 权威状态在 `kernel/` 的 C/C++ 内核中：架构、堆、调度器、系统调用表与驱动总线。
//! Rust 负责硬件探测与 UI，并把探测结果上报给内核。1.3.0 恢复 e1000 驱动、
//! DHCP 动态地址分配与 DNS 解析。

use crate::ckernel;
use crate::efi::*;

pub const SUBSYS_TOTAL: usize = 9;

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum State {
    Down = 0,
    Degraded = 1,
    Ready = 2,
}

#[derive(Clone, Copy)]
pub struct Subsystem {
    pub name: &'static str,
    pub state: State,
    pub detail: &'static str,
}

static mut SUBS: [Subsystem; SUBSYS_TOTAL] = [
    Subsystem { name: "Kernel Core", state: State::Down, detail: "" },
    Subsystem { name: "Video", state: State::Down, detail: "" },
    Subsystem { name: "Input", state: State::Down, detail: "" },
    Subsystem { name: "Storage", state: State::Down, detail: "" },
    Subsystem { name: "Network", state: State::Down, detail: "" },
    Subsystem { name: "Audio", state: State::Down, detail: "" },
    Subsystem { name: "UI", state: State::Down, detail: "" },
    Subsystem { name: "Ring3", state: State::Down, detail: "" },
    Subsystem { name: "Updates", state: State::Down, detail: "" },
];

pub fn subs() -> &'static [Subsystem; SUBSYS_TOTAL] {
    unsafe { &*core::ptr::addr_of!(SUBS) }
}

pub fn ready_count() -> usize {
    ckernel::ready()
}

pub fn ready_or_degraded() -> usize {
    ckernel::active()
}

pub fn state_name(s: State) -> &'static str {
    match s {
        State::Ready => "就绪",
        State::Degraded => "降级",
        State::Down => "未就绪",
    }
}

fn from_ck(v: u8) -> State {
    match v {
        2 => State::Ready,
        1 => State::Degraded,
        _ => State::Down,
    }
}

/// 把 C/C++ 内核中的权威状态快照回 Rust 表，供 UI 直接读取。
unsafe fn sync_from_kernel() {
    let t = &mut *core::ptr::addr_of_mut!(SUBS);
    let n = ckernel::subsys_count();
    let mut i = 0;
    while i < SUBSYS_TOTAL {
        if i < n {
            t[i].name = ckernel::subsys_name(i);
            t[i].detail = ckernel::subsys_detail(i);
            t[i].state = from_ck(ckernel::subsys_state(i));
        } else {
            t[i].state = State::Down;
        }
        i += 1;
    }
}

pub static mut KCON: [u8; 512] = [0; 512];
pub static mut KCON_LEN: usize = 0;
pub static mut SYS_EXIT: bool = false;

unsafe extern "efiapi" fn sys_console(
    a1: u64,
    a2: u64,
    _a3: u64,
    _out: *mut u64,
) -> i64 {
    let base = crate::ring3::USER_BASE;
    if a1 < base || a1 >= base + 0x2000 || a2 > 256 {
        KCON_LEN = 0;
        return 0;
    }
    let p = a1 as *const u8;
    let b = &mut *core::ptr::addr_of_mut!(KCON);
    let n = a2 as usize;
    let mut i = 0;
    while i < n {
        b[i] = *p.add(i);
        i += 1;
    }
    KCON_LEN = n;
    n as i64
}

unsafe extern "efiapi" fn sys_exit(
    _a1: u64,
    _a2: u64,
    _a3: u64,
    _out: *mut u64,
) -> i64 {
    SYS_EXIT = true;
    0
}

unsafe extern "efiapi" fn sys_uptime(
    _a1: u64,
    _a2: u64,
    _a3: u64,
    _out: *mut u64,
) -> i64 {
    uptime() as i64
}

pub unsafe fn console_out() -> &'static [u8] {
    let b = &*core::ptr::addr_of!(KCON);
    let n = KCON_LEN;
    &b[..n.min(b.len())]
}

pub fn exit_requested() -> bool {
    unsafe { SYS_EXIT }
}

pub fn drop_syscall() {
    let _ = ckernel::syscall_dispatch(2, 0, 0, 0);
}

/// 初始化 C/C++ 内核核心，上报各子系统探测结果，注册任务与系统调用。
pub unsafe fn init() {
    ckernel::init();

    let vn = crate::video::name();
    ckernel::set_state(
        ckernel::SUB_VIDEO,
        if !vn.is_empty() { ckernel::ST_READY } else { ckernel::ST_DOWN },
        vn,
    );

    let id = crate::input::describe();
    ckernel::set_state(
        ckernel::SUB_INPUT,
        if !id.is_empty() { ckernel::ST_READY } else { ckernel::ST_DOWN },
        id,
    );

    ckernel::set_state(ckernel::SUB_STORAGE, ckernel::ST_READY, "FAT16/FAT32 + VFS");

    let nic = crate::net::info();
    if nic.present {
        if crate::netstack::has_lease() {
            ckernel::set_state(ckernel::SUB_NETWORK, ckernel::ST_READY, "e1000 · DHCP 已分配");
        } else {
            ckernel::set_state(ckernel::SUB_NETWORK, ckernel::ST_DEGRADED, "e1000 · 等待 DHCP");
        }
    } else {
        ckernel::set_state(ckernel::SUB_NETWORK, ckernel::ST_DOWN, "未发现 e1000");
    }

    ckernel::set_state(
        ckernel::SUB_AUDIO,
        if crate::audio::ok() { ckernel::ST_READY } else { ckernel::ST_DEGRADED },
        crate::audio::name(),
    );
    ckernel::set_state(ckernel::SUB_UI, ckernel::ST_DOWN, "Compositor");
    ckernel::set_state(ckernel::SUB_RING3, ckernel::ST_READY, "CPL3 + dual page tables");
    ckernel::set_state(ckernel::SUB_UPDATES, ckernel::ST_READY, "离线 .updpkg + 本地缓存");

    let t_init = ckernel::task_register("init", 3);
    let t_comp = ckernel::task_register("compositor", 2);
    let t_shell = ckernel::task_register("shell", 2);
    if t_comp >= 0 {
        ckernel::task_set_state(t_comp, ckernel::TASK_READY);
    }
    if t_shell >= 0 {
        ckernel::task_set_state(t_shell, ckernel::TASK_READY);
    }
    if t_init >= 0 {
        /* 引导完成后 init 任务阻塞，留下 compositor/shell 等权轮转。 */
        ckernel::task_set_state(t_init, ckernel::TASK_BLOCKED);
    }

    let _ = ckernel::syscall_register(1, "console_write", sys_console);
    let _ = ckernel::syscall_register(2, "exit", sys_exit);
    let _ = ckernel::syscall_register(3, "uptime", sys_uptime);

    sync_from_kernel();

    serial_print("[kernel] C/C++ core ready, drivers bound=");
    serial_u32(ckernel::driver_bound() as u32);
    serial_print("[kernel] tasks registered, syscalls=");
    serial_u32(ckernel::syscall_count() as u32);
    let st = ckernel::selftest();
    if st != 0 {
        serial_print("[kernel] selftest failed code=");
        serial_u32(st as u32);
    }
    ckernel::diag();
    serial_print("[kernel] subsystems ready=");
    serial_u32(ready_count() as u32);
}

pub unsafe fn ui_ready() {
    ckernel::set_state(ckernel::SUB_UI, ckernel::ST_READY, "Rust Compositor + Dock");
    sync_from_kernel();
    let _ = ckernel::task_yield();
}

pub fn yield_now() {
    let _ = ckernel::task_yield();
}

pub unsafe fn status_line(out: &mut [u8]) -> usize {
    let mut l = 0usize;
    for c in "C/C++ 内核 · ".bytes() {
        if l < out.len() {
            out[l] = c;
            l += 1;
        }
    }
    l += crate::hw::num2(&mut out[l..], ready_count() as u32, 1);
    for c in "/".bytes() {
        if l < out.len() {
            out[l] = c;
            l += 1;
        }
    }
    l += crate::hw::num2(&mut out[l..], SUBSYS_TOTAL as u32, 1);
    for c in " · 驱动 ".bytes() {
        if l < out.len() {
            out[l] = c;
            l += 1;
        }
    }
    l += crate::hw::num2(&mut out[l..], ckernel::driver_bound() as u32, 1);
    for c in "/".bytes() {
        if l < out.len() {
            out[l] = c;
            l += 1;
        }
    }
    l += crate::hw::num2(&mut out[l..], ckernel::driver_count() as u32, 1);
    l
}

pub fn cores() -> u32 {
    crate::hw::cores() as u32
}

pub unsafe fn mem_stats() -> (u64, u64) {
    crate::hw::mem_kb()
}

pub fn uptime() -> u32 {
    crate::hw::uptime_secs()
}

pub fn video_name() -> &'static str {
    crate::video::name()
}

pub fn input_desc() -> &'static str {
    crate::input::describe()
}

pub fn audio_name() -> &'static str {
    crate::audio::name()
}

pub fn net_info() -> &'static crate::net::Nic {
    crate::net::info()
}

pub fn ping(ip: [u8; 4], timeout_ms: u32) -> bool {
    unsafe { crate::net::ping(ip, timeout_ms) }
}

pub fn windows() -> usize {
    unsafe { crate::ui::window_count() }
}

pub fn driver_count() -> usize {
    ckernel::driver_count()
}

pub fn driver_bound() -> usize {
    ckernel::driver_bound()
}

pub fn driver_builtin() -> usize {
    ckernel::driver_builtin()
}

pub fn driver_module() -> usize {
    ckernel::driver_module()
}

pub fn driver_name(i: usize) -> &'static str {
    ckernel::driver_name(i)
}

pub fn driver_bus_name(i: usize) -> &'static str {
    ckernel::bus_name(ckernel::driver_bus(i))
}

pub fn driver_kind_name(i: usize) -> &'static str {
    ckernel::kind_name(ckernel::driver_kind(i))
}

pub fn driver_is_bound(i: usize) -> bool {
    ckernel::driver_is_bound(i)
}

pub fn kernel_kind() -> &'static str {
    ckernel::kind()
}

pub fn kernel_arch() -> &'static str {
    ckernel::arch()
}

pub fn kernel_ticks() -> u64 {
    ckernel::ticks()
}

pub fn heap_used() -> u64 {
    ckernel::heap_stats().used
}

pub fn heap_total() -> u64 {
    ckernel::heap_stats().total
}

pub fn task_count() -> usize {
    ckernel::task_count()
}

pub fn task_switches() -> u32 {
    ckernel::task_switches()
}

pub fn syscall_count() -> usize {
    ckernel::syscall_count()
}

pub fn syscall_total() -> u64 {
    ckernel::syscall_total()
}

pub fn secret_active(id: u32) -> bool {
    ckernel::secret_active(id)
}

pub fn secret_toggle(id: u32) -> i32 {
    ckernel::secret_toggle(id)
}

pub fn secret_enable(id: u32) -> i32 {
    ckernel::secret_enable(id)
}

pub fn secret_active_count() -> usize {
    ckernel::secret_active_count()
}

/// 内核系统调用结果。Console 返回已拷贝到内核缓冲的用户输出。
pub enum SysResult {
    Value(u64),
    Console(&'static [u8]),
    Exit,
    Unknown,
}

pub static SYSCALL_NAMES: [&str; 3] = ["console_write", "exit", "uptime"];

/// 统一系统调用入口：ring3 只能通过这里访问内核服务。
/// 编号解析与分发由 C 内核完成，Rust 只注册处理函数并读取结果。
pub unsafe fn syscall(num: u64, a1: u64, a2: u64) -> SysResult {
    let (r, _) = ckernel::syscall_dispatch(num as u32, a1, a2, 0);
    if r < 0 {
        return SysResult::Unknown;
    }
    match num {
        1 => SysResult::Console(console_out()),
        2 => {
            SYS_EXIT = false;
            SysResult::Exit
        }
        3 => SysResult::Value(r as u64),
        _ => SysResult::Unknown,
    }
}