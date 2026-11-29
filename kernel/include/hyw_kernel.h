/* HYWOS 1.2.8 内核公共 C/C++ API
 *
 * 内核核心（引导、架构、内存、调度、系统调用、驱动总线、诊断）全部由 C/C++ 实现；
 * Rust 只保留桌面合成器、窗口与应用（UI 层）。所有导出函数使用 Microsoft x64 ABI
 * (ms_abi)，与 Rust 的 extern "efiapi" 对齐。
 */
#ifndef HYW_KERNEL_H
#define HYW_KERNEL_H

#define HYW_ABI __attribute__((ms_abi))
#define HYW_KERNEL_API __attribute__((visibility("hidden"))) HYW_ABI

#ifdef __cplusplus
extern "C" {
#endif

#define HYW_KERNEL_VERSION "1.2.8"
#define HYW_SECRET_COUNT 5

enum {
    HYW_DOWN = 0,
    HYW_DEGRADED = 1,
    HYW_READY = 2
};

enum {
    HYW_BUS_NONE = 0,
    HYW_BUS_PCI = 1,
    HYW_BUS_USB = 2,
    HYW_BUS_VIRTIO = 3,
    HYW_BUS_PS2 = 4,
    HYW_BUS_PLATFORM = 5
};

enum {
    HYW_DRIVER_BUILTIN = 0,
    HYW_DRIVER_MODULE = 1
};

enum {
    HYW_TASK_UNUSED = 0,
    HYW_TASK_READY = 1,
    HYW_TASK_RUNNING = 2,
    HYW_TASK_BLOCKED = 3
};

#define HYW_MAX_SUBSYS 12
#define HYW_MAX_DRIVERS 40
#define HYW_MAX_TASKS 16
#define HYW_MAX_SYSCALLS 24

/* 固定子系统索引，Rust 侧按同一顺序上报状态。1.2.8 恢复网络子系统。 */
enum {
    HYW_SUB_KERNEL = 0,
    HYW_SUB_VIDEO = 1,
    HYW_SUB_INPUT = 2,
    HYW_SUB_STORAGE = 3,
    HYW_SUB_NETWORK = 4,
    HYW_SUB_AUDIO = 5,
    HYW_SUB_UI = 6,
    HYW_SUB_RING3 = 7,
    HYW_SUB_UPDATES = 8,
    HYW_SUB_TOTAL_FIXED = 9
};

typedef struct {
    unsigned long long total;
    unsigned long long used;
    unsigned long long free_bytes;
    unsigned long long peak;
    unsigned long long allocs;
    unsigned long long frees;
} HywHeapStats;

typedef long long (HYW_ABI *HywSyscallFn)(
    unsigned long long a1,
    unsigned long long a2,
    unsigned long long a3,
    unsigned long long *out);

/* ---- 内核核心 ---- */
HYW_KERNEL_API void hyw_kernel_init(void);
HYW_KERNEL_API const char *hyw_kernel_kind(void);
HYW_KERNEL_API const char *hyw_kernel_arch(void);
HYW_KERNEL_API const char *hyw_kernel_version(void);
HYW_KERNEL_API unsigned int hyw_kernel_caps(void);

HYW_KERNEL_API unsigned int hyw_subsys_count(void);
HYW_KERNEL_API const char *hyw_subsys_name(unsigned int index);
HYW_KERNEL_API const char *hyw_subsys_detail(unsigned int index);
HYW_KERNEL_API int hyw_subsys_state(unsigned int index);
HYW_KERNEL_API unsigned int hyw_subsys_ready(void);
HYW_KERNEL_API unsigned int hyw_subsys_active(void);
HYW_KERNEL_API void hyw_subsys_set(unsigned int index, int state, const char *detail);
HYW_KERNEL_API int hyw_subsys_register(const char *name, const char *detail);

HYW_KERNEL_API unsigned long long hyw_kernel_ticks(void);
HYW_KERNEL_API void hyw_kernel_tick(void);

/* ---- 架构、时间与调试串口 ---- */
HYW_KERNEL_API void hyw_arch_init(void);
HYW_KERNEL_API unsigned long long hyw_rdtsc(void);
HYW_KERNEL_API unsigned long long hyw_tsc_hz(void);
HYW_KERNEL_API unsigned long long hyw_uptime_ms(void);
HYW_KERNEL_API unsigned long long hyw_uptime_sec(void);

HYW_KERNEL_API void hyw_serial_init(void);
HYW_KERNEL_API void hyw_serial_write(const char *s);
HYW_KERNEL_API void hyw_serial_write_n(const char *s, unsigned long long n);
HYW_KERNEL_API void hyw_serial_u64(unsigned long long v);
HYW_KERNEL_API void hyw_serial_hex(unsigned long long v);

HYW_KERNEL_API void hyw_arch_idt_get(void *out10);
HYW_KERNEL_API void hyw_arch_idt_set(const void *in10);
HYW_KERNEL_API void hyw_arch_idt_set_gate(unsigned char *idt, unsigned int vec,
                                          unsigned long long handler,
                                          unsigned short sel, unsigned char attr);
HYW_KERNEL_API unsigned long long hyw_arch_cr3(void);
HYW_KERNEL_API unsigned long long hyw_arch_cr4(void);
HYW_KERNEL_API void hyw_arch_set_cr3(unsigned long long v);
HYW_KERNEL_API void hyw_arch_set_cr4(unsigned long long v);
HYW_KERNEL_API unsigned int hyw_arch_cpu_vendor(char *out, unsigned int cap);
HYW_KERNEL_API void hyw_arch_halt(void);

/* ---- 内核堆 ---- */
HYW_KERNEL_API void hyw_heap_init(void);
HYW_KERNEL_API void *hyw_kmalloc(unsigned long long size);
HYW_KERNEL_API void *hyw_kcalloc(unsigned long long n, unsigned long long size);
HYW_KERNEL_API void hyw_kfree(void *p);
HYW_KERNEL_API void hyw_heap_stats(HywHeapStats *out);
HYW_KERNEL_API int hyw_heap_selftest(void);

/* ---- 协作调度器 ---- */
HYW_KERNEL_API void hyw_sched_init(void);
HYW_KERNEL_API int hyw_task_register(const char *name, unsigned int prio);
HYW_KERNEL_API void hyw_task_set_state(int id, int state);
HYW_KERNEL_API int hyw_task_yield(void);
HYW_KERNEL_API unsigned int hyw_task_count(void);
HYW_KERNEL_API unsigned int hyw_task_switches(void);
HYW_KERNEL_API const char *hyw_task_name(unsigned int index);
HYW_KERNEL_API int hyw_task_state(unsigned int index);
HYW_KERNEL_API unsigned int hyw_task_prio(unsigned int index);
HYW_KERNEL_API unsigned long long hyw_task_switch_of(unsigned int index);

/* ---- 系统调用注册表（内核持有分发权） ---- */
HYW_KERNEL_API void hyw_syscall_init(void);
HYW_KERNEL_API int hyw_syscall_register(unsigned int num, const char *name, HywSyscallFn fn);
HYW_KERNEL_API long long hyw_syscall_dispatch(unsigned int num,
                                              unsigned long long a1,
                                              unsigned long long a2,
                                              unsigned long long a3,
                                              unsigned long long *out);
HYW_KERNEL_API unsigned int hyw_syscall_count(void);
HYW_KERNEL_API const char *hyw_syscall_name(unsigned int index);
HYW_KERNEL_API unsigned long long hyw_syscall_calls(unsigned int index);
HYW_KERNEL_API unsigned long long hyw_syscall_total(void);

/* ---- 内核秘密状态（彩蛋由 UI 触发，状态由内核持有） ---- */
HYW_KERNEL_API unsigned int hyw_secret_count(void);
HYW_KERNEL_API int hyw_secret_enable(unsigned int id);
HYW_KERNEL_API int hyw_secret_disable(unsigned int id);
HYW_KERNEL_API int hyw_secret_toggle(unsigned int id);
HYW_KERNEL_API int hyw_secret_active(unsigned int id);
HYW_KERNEL_API unsigned int hyw_secret_active_count(void);
HYW_KERNEL_API unsigned int hyw_secret_unlocks(void);

/* ---- 驱动总线（由 C++ 实现） ---- */
HYW_KERNEL_API void hyw_drivers_bootstrap(void);
HYW_KERNEL_API unsigned int hyw_driver_count(void);
HYW_KERNEL_API unsigned int hyw_driver_bound(void);
HYW_KERNEL_API unsigned int hyw_driver_builtin(void);
HYW_KERNEL_API unsigned int hyw_driver_module(void);
HYW_KERNEL_API const char *hyw_driver_name(unsigned int index);
HYW_KERNEL_API int hyw_driver_bus(unsigned int index);
HYW_KERNEL_API int hyw_driver_kind(unsigned int index);
HYW_KERNEL_API int hyw_driver_is_bound(unsigned int index);
HYW_KERNEL_API unsigned int hyw_driver_bind_all(void);
HYW_KERNEL_API unsigned int hyw_driver_unbind_all(void);
HYW_KERNEL_API int hyw_driver_register(const char *name, int bus, int kind,
                                       unsigned int vendor, unsigned int device,
                                       int (*probe)(void *ctx), void *ctx);

/* ---- 诊断、自检与崩溃 ---- */
HYW_KERNEL_API int hyw_selftest(void);
HYW_KERNEL_API void hyw_kernel_diag(void);
HYW_KERNEL_API void hyw_kernel_panic(const char *msg);

#ifdef __cplusplus
}
#endif

#endif /* HYW_KERNEL_H */