/* HYWOS 系统调用注册表（C 实现）
 *
 * 内核拥有 syscall 表与分发权。Rust ring3 只负责把 int 0x80 的寄存器保存下来，
 * 真正的编号解析、权限判定、调用计数与分发都在这里完成。
 */
#include "hyw_kernel.h"

typedef struct {
    char name[24];
    HywSyscallFn fn;
    unsigned long long calls;
    int used;
} HywSyscall;

static HywSyscall gSyscalls[HYW_MAX_SYSCALLS];
static unsigned int gSyscallCount = 0;
static unsigned long long gTotalCalls = 0;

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

void hyw_syscall_init(void) {
    unsigned int i;
    for (i = 0; i < HYW_MAX_SYSCALLS; i++) {
        gSyscalls[i].name[0] = 0;
        gSyscalls[i].fn = 0;
        gSyscalls[i].calls = 0;
        gSyscalls[i].used = 0;
    }
    gSyscallCount = 0;
    gTotalCalls = 0;
}

int hyw_syscall_register(unsigned int num, const char *name, HywSyscallFn fn) {
    if (num >= HYW_MAX_SYSCALLS || fn == 0) {
        return -1;
    }
    if (gSyscalls[num].used) {
        return -2;
    }
    gSyscalls[num].used = 1;
    gSyscalls[num].fn = fn;
    gSyscalls[num].calls = 0;
    copy_str(gSyscalls[num].name, sizeof(gSyscalls[num].name), name);
    gSyscallCount++;
    return 0;
}

long long hyw_syscall_dispatch(unsigned int num,
                               unsigned long long a1,
                               unsigned long long a2,
                               unsigned long long a3,
                               unsigned long long *out) {
    if (out != 0) {
        *out = 0;
    }
    if (num >= HYW_MAX_SYSCALLS || !gSyscalls[num].used) {
        return -1;
    }
    gSyscalls[num].calls++;
    gTotalCalls++;
    return gSyscalls[num].fn(a1, a2, a3, out);
}

unsigned int hyw_syscall_count(void) {
    return gSyscallCount;
}

const char *hyw_syscall_name(unsigned int index) {
    if (index >= HYW_MAX_SYSCALLS || !gSyscalls[index].used) {
        return "";
    }
    return gSyscalls[index].name;
}

unsigned long long hyw_syscall_calls(unsigned int index) {
    if (index >= HYW_MAX_SYSCALLS || !gSyscalls[index].used) {
        return 0;
    }
    return gSyscalls[index].calls;
}

unsigned long long hyw_syscall_total(void) {
    return gTotalCalls;
}