/* HYWOS 1.2.8 内核核心（C 实现）
 *
 * 与 1.2.6 的“薄注册表”不同，这里持有真正的内核职责：
 *   - 架构初始化（CPUID/TSC/串口/IDT 辅助）
 *   - 4 MiB 内核堆与内存原语
 *   - 协作调度器任务表
 *   - 系统调用注册表与分发
 *   - 子系统状态机、驱动总线装配、自检与诊断
 *   - 5 个内核秘密槽位（彩蛋触发由 Rust UI 完成，状态由内核持有）
 */
#include "hyw_kernel.h"

typedef struct {
    char name[32];
    char detail[96];
    int state;
    int used;
} HywSubsys;

static HywSubsys gSubs[HYW_MAX_SUBSYS];
static unsigned int gSubCount = 0;
static unsigned long long gTicks = 0;
static int gInited = 0;

static unsigned int gSecretMask = 0;
static unsigned int gSecretUnlocks = 0;
static unsigned char *gKernelObject = 0;

static void copy_str(char *dst, unsigned int cap, const char *src) {
    unsigned int i = 0;
    if (dst == 0 || cap == 0) {
        return;
    }
    if (src == 0) {
        dst[0] = 0;
        return;
    }
    while (src[i] != 0 && i + 1 < cap) {
        dst[i] = src[i];
        i++;
    }
    dst[i] = 0;
}

static int register_one(const char *name, const char *detail) {
    HywSubsys *s;
    if (gSubCount >= HYW_MAX_SUBSYS) {
        return -1;
    }
    s = &gSubs[gSubCount];
    copy_str(s->name, sizeof(s->name), name);
    copy_str(s->detail, sizeof(s->detail), detail);
    s->state = HYW_DOWN;
    s->used = 1;
    return (int)gSubCount++;
}

static void register_fixed(void) {
    register_one("Kernel Core", "C/C++ 内核 · 架构/堆/调度/系统调用");
    register_one("Video", "图形子系统");
    register_one("Input", "输入子系统");
    register_one("Storage", "存储子系统");
    register_one("Network", "e1000 + DHCP/DNS 网络子系统");
    register_one("Audio", "音频子系统");
    register_one("UI", "Rust 合成器与桌面");
    register_one("Ring3", "用户态与双页表");
    register_one("Updates", "离线系统更新");
}

void hyw_kernel_init(void) {
    unsigned int i;
    if (gInited) {
        return;
    }
    gInited = 1;

    hyw_arch_init();
    hyw_heap_init();
    hyw_sched_init();
    hyw_syscall_init();
    gSecretMask = 0;
    gSecretUnlocks = 0;

    /* 内核长期对象：证明内核堆在引导后持续持有内存。 */
    gKernelObject = (unsigned char *)hyw_kmalloc(4096);
    if (gKernelObject != 0) {
        gKernelObject[0] = 0x48;
        gKernelObject[1] = 0x59;
    }

    register_fixed();

    hyw_drivers_bootstrap();
    hyw_driver_bind_all();

    if (gSubCount > HYW_SUB_KERNEL) {
        gSubs[HYW_SUB_KERNEL].state = HYW_READY;
        copy_str(gSubs[HYW_SUB_KERNEL].detail,
                 sizeof(gSubs[HYW_SUB_KERNEL].detail),
                 "C/C++ 内核 · C++ 驱动总线 · 4MiB 内核堆");
    }

    for (i = gSubCount; i < HYW_MAX_SUBSYS; i++) {
        gSubs[i].used = 0;
        gSubs[i].state = HYW_DOWN;
        gSubs[i].name[0] = 0;
        gSubs[i].detail[0] = 0;
    }
}

const char *hyw_kernel_kind(void) {
    return "c-cpp-core";
}

const char *hyw_kernel_arch(void) {
    return "x86_64 C/C++ kernel (UEFI+BIOS) + Rust UI";
}

const char *hyw_kernel_version(void) {
    return HYW_KERNEL_VERSION;
}

unsigned int hyw_kernel_caps(void) {
    unsigned int c = 0;
    c |= 1u << 0; /* 混合内核 */
    c |= 1u << 1; /* C 内核核心 */
    c |= 1u << 2; /* C++ 驱动总线 */
    c |= 1u << 3; /* 内核堆 */
    c |= 1u << 4; /* 协作调度器 */
    c |= 1u << 5; /* 系统调用注册表 */
    c |= 1u << 6; /* UEFI 引导 */
    c |= 1u << 7; /* BIOS 引导 */
    c |= 1u << 8; /* 内核秘密槽 */
    c |= 1u << 9; /* e1000 以太网 */
    c |= 1u << 10; /* DHCP / DNS */
    return c;
}

unsigned int hyw_subsys_count(void) {
    return gSubCount;
}

const char *hyw_subsys_name(unsigned int index) {
    if (index >= gSubCount) {
        return "";
    }
    return gSubs[index].name;
}

const char *hyw_subsys_detail(unsigned int index) {
    if (index >= gSubCount) {
        return "";
    }
    return gSubs[index].detail;
}

int hyw_subsys_state(unsigned int index) {
    if (index >= gSubCount) {
        return HYW_DOWN;
    }
    return gSubs[index].state;
}

unsigned int hyw_subsys_ready(void) {
    unsigned int i;
    unsigned int n = 0;
    for (i = 0; i < gSubCount; i++) {
        if (gSubs[i].state == HYW_READY) {
            n++;
        }
    }
    return n;
}

unsigned int hyw_subsys_active(void) {
    unsigned int i;
    unsigned int n = 0;
    for (i = 0; i < gSubCount; i++) {
        if (gSubs[i].state != HYW_DOWN) {
            n++;
        }
    }
    return n;
}

void hyw_subsys_set(unsigned int index, int state, const char *detail) {
    if (index >= gSubCount) {
        return;
    }
    if (state < HYW_DOWN) {
        state = HYW_DOWN;
    }
    if (state > HYW_READY) {
        state = HYW_READY;
    }
    gSubs[index].state = state;
    if (detail != 0) {
        copy_str(gSubs[index].detail, sizeof(gSubs[index].detail), detail);
    }
}

int hyw_subsys_register(const char *name, const char *detail) {
    return register_one(name, detail);
}

unsigned long long hyw_kernel_ticks(void) {
    return gTicks;
}

void hyw_kernel_tick(void) {
    gTicks++;
}

unsigned int hyw_secret_count(void) {
    return HYW_SECRET_COUNT;
}

int hyw_secret_enable(unsigned int id) {
    if (id >= HYW_SECRET_COUNT) {
        return 0;
    }
    if ((gSecretMask & (1u << id)) == 0) {
        gSecretMask |= 1u << id;
        gSecretUnlocks++;
    }
    return 1;
}

int hyw_secret_disable(unsigned int id) {
    if (id >= HYW_SECRET_COUNT) {
        return 0;
    }
    gSecretMask &= ~(1u << id);
    return 1;
}

int hyw_secret_toggle(unsigned int id) {
    if (id >= HYW_SECRET_COUNT) {
        return 0;
    }
    if (gSecretMask & (1u << id)) {
        return hyw_secret_disable(id);
    }
    return hyw_secret_enable(id);
}

int hyw_secret_active(unsigned int id) {
    if (id >= HYW_SECRET_COUNT) {
        return 0;
    }
    return (gSecretMask & (1u << id)) ? 1 : 0;
}

unsigned int hyw_secret_active_count(void) {
    unsigned int i;
    unsigned int n = 0;
    for (i = 0; i < HYW_SECRET_COUNT; i++) {
        if (gSecretMask & (1u << i)) {
            n++;
        }
    }
    return n;
}

unsigned int hyw_secret_unlocks(void) {
    return gSecretUnlocks;
}

int hyw_selftest(void) {
    unsigned int i;
    unsigned int ready;
    if (gSubCount < HYW_SUB_TOTAL_FIXED) {
        return 1;
    }
    if (hyw_driver_count() == 0) {
        return 2;
    }
    if (hyw_heap_selftest() != 0) {
        return 3;
    }
    if (hyw_secret_count() != HYW_SECRET_COUNT) {
        return 4;
    }
    ready = hyw_subsys_ready();
    if (ready > gSubCount) {
        return 5;
    }
    for (i = 0; i < gSubCount; i++) {
        if (gSubs[i].state != HYW_DOWN &&
            gSubs[i].state != HYW_DEGRADED &&
            gSubs[i].state != HYW_READY) {
            return 6;
        }
    }
    if (hyw_driver_bound() > hyw_driver_count()) {
        return 7;
    }
    if (hyw_syscall_count() > HYW_MAX_SYSCALLS) {
        return 8;
    }
    return 0;
}

void hyw_kernel_diag(void) {
    HywHeapStats hs;
    unsigned int i;
    char vendor[16];

    hyw_serial_init();
    hyw_serial_write("[kernel] HYWOS ");
    hyw_serial_write(HYW_KERNEL_VERSION);
    hyw_serial_write(" C/C++ core\n");

    hyw_arch_cpu_vendor(vendor, sizeof(vendor));
    hyw_serial_write("[kernel] cpu=");
    hyw_serial_write(vendor);
    hyw_serial_write(" tsc_hz=");
    hyw_serial_u64(hyw_tsc_hz());
    hyw_serial_write(" uptime_ms=");
    hyw_serial_u64(hyw_uptime_ms());
    hyw_serial_write("\n");

    hyw_heap_stats(&hs);
    hyw_serial_write("[kernel] heap total=");
    hyw_serial_u64(hs.total);
    hyw_serial_write(" used=");
    hyw_serial_u64(hs.used);
    hyw_serial_write(" peak=");
    hyw_serial_u64(hs.peak);
    hyw_serial_write(" allocs=");
    hyw_serial_u64(hs.allocs);
    hyw_serial_write("\n");

    hyw_serial_write("[kernel] tasks=");
    hyw_serial_u64(hyw_task_count());
    hyw_serial_write(" switches=");
    hyw_serial_u64(hyw_task_switches());
    hyw_serial_write(" syscall_table=");
    hyw_serial_u64(hyw_syscall_count());
    hyw_serial_write(" calls=");
    hyw_serial_u64(hyw_syscall_total());
    hyw_serial_write("\n");

    for (i = 0; i < HYW_MAX_SYSCALLS; i++) {
        if (hyw_syscall_name(i)[0] != 0) {
            hyw_serial_write("[kernel] syscall ");
            hyw_serial_u64(i);
            hyw_serial_write(" ");
            hyw_serial_write(hyw_syscall_name(i));
            hyw_serial_write(" calls=");
            hyw_serial_u64(hyw_syscall_calls(i));
            hyw_serial_write("\n");
        }
    }
    if (gKernelObject != 0) {
        hyw_serial_write("[kernel] kernel object=");
        hyw_serial_hex((unsigned long long)(unsigned long)gKernelObject);
        hyw_serial_write("\n");
    }

    hyw_serial_write("[kernel] drivers=");
    hyw_serial_u64(hyw_driver_count());
    hyw_serial_write(" bound=");
    hyw_serial_u64(hyw_driver_bound());
    hyw_serial_write(" builtin=");
    hyw_serial_u64(hyw_driver_builtin());
    hyw_serial_write(" module=");
    hyw_serial_u64(hyw_driver_module());
    hyw_serial_write("\n");

    hyw_serial_write("[kernel] secrets=");
    hyw_serial_u64(hyw_secret_active_count());
    hyw_serial_write("/");
    hyw_serial_u64(HYW_SECRET_COUNT);
    hyw_serial_write(" unlocks=");
    hyw_serial_u64(hyw_secret_unlocks());
    hyw_serial_write("\n");

    for (i = 0; i < hyw_subsys_count(); i++) {
        hyw_serial_write("[kernel] subsys ");
        hyw_serial_u64(i);
        hyw_serial_write(" ");
        hyw_serial_write(hyw_subsys_name(i));
        hyw_serial_write(" state=");
        hyw_serial_u64((unsigned long long)hyw_subsys_state(i));
        hyw_serial_write("\n");
    }

    hyw_serial_write("[kernel] selftest=");
    hyw_serial_u64((unsigned long long)hyw_selftest());
    hyw_serial_write("\n");
}