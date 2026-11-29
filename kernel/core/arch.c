/* HYWOS 架构层（C 实现）
 *
 * 负责 x86_64 的基础设施：CPUID、TSC 时基、COM1 串口、IDT/CR 寄存器访问。
 * 不依赖 libc、不依赖 Rust 运行时。
 */
#include "hyw_kernel.h"

typedef struct {
    unsigned short limit;
    unsigned long long base;
} __attribute__((packed)) IdtPtr;

static unsigned long long gTscStart = 0;
static unsigned long long gTscHz = 0;
static unsigned int gSerialReady = 0;
static char gVendor[16];

static inline void outb(unsigned short port, unsigned char v) {
    __asm__ __volatile__("outb %0, %1" : : "a"(v), "Nd"(port));
}

static inline unsigned char inb(unsigned short port) {
    unsigned char v;
    __asm__ __volatile__("inb %1, %0" : "=a"(v) : "Nd"(port));
    return v;
}

static inline void cpuid(unsigned int leaf, unsigned int sub,
                         unsigned int *a, unsigned int *b,
                         unsigned int *c, unsigned int *d) {
    __asm__ __volatile__("cpuid"
                         : "=a"(*a), "=b"(*b), "=c"(*c), "=d"(*d)
                         : "a"(leaf), "c"(sub));
}

void hyw_serial_init(void) {
    if (gSerialReady) {
        return;
    }
    gSerialReady = 1;
    outb(0x3F8 + 1, 0x00); /* 关闭中断 */
    outb(0x3F8 + 3, 0x80); /* DLAB */
    outb(0x3F8 + 0, 0x01); /* 115200 baud */
    outb(0x3F8 + 1, 0x00);
    outb(0x3F8 + 3, 0x03); /* 8N1 */
    outb(0x3F8 + 2, 0xC7); /* FIFO */
    outb(0x3F8 + 4, 0x0B); /* IRQ 关闭，RTS/DSR */
}

void hyw_serial_write(const char *s) {
    if (!gSerialReady) {
        hyw_serial_init();
    }
    if (s == 0) {
        return;
    }
    while (*s != 0) {
        char c = *s++;
        if (c == '\n') {
            while ((inb(0x3F8 + 5) & 0x20) == 0) {
            }
            outb(0x3F8, '\r');
        }
        while ((inb(0x3F8 + 5) & 0x20) == 0) {
        }
        outb(0x3F8, (unsigned char)c);
    }
}

void hyw_serial_write_n(const char *s, unsigned long long n) {
    unsigned long long i;
    if (!gSerialReady) {
        hyw_serial_init();
    }
    if (s == 0) {
        return;
    }
    for (i = 0; i < n; i++) {
        char c = s[i];
        if (c == '\n') {
            while ((inb(0x3F8 + 5) & 0x20) == 0) {
            }
            outb(0x3F8, '\r');
        }
        while ((inb(0x3F8 + 5) & 0x20) == 0) {
        }
        outb(0x3F8, (unsigned char)c);
    }
}

void hyw_serial_u64(unsigned long long v) {
    char b[24];
    int n = 0;
    if (v == 0) {
        hyw_serial_write("0");
        return;
    }
    while (v > 0 && n < 23) {
        b[n++] = (char)('0' + (v % 10));
        v /= 10;
    }
    while (n > 0) {
        char c[2];
        c[0] = b[--n];
        c[1] = 0;
        hyw_serial_write(c);
    }
}

void hyw_serial_hex(unsigned long long v) {
    static const char *hex = "0123456789abcdef";
    char b[20];
    int n = 0;
    hyw_serial_write("0x");
    if (v == 0) {
        hyw_serial_write("0");
        return;
    }
    while (v > 0 && n < 18) {
        b[n++] = hex[v & 0xF];
        v >>= 4;
    }
    while (n > 0) {
        char c[2];
        c[0] = b[--n];
        c[1] = 0;
        hyw_serial_write(c);
    }
}

void hyw_arch_init(void) {
    unsigned int a, b, c, d;

    hyw_serial_init();

    cpuid(0, 0, &a, &b, &c, &d);
    gVendor[0] = (char)(b & 0xFF);
    gVendor[1] = (char)((b >> 8) & 0xFF);
    gVendor[2] = (char)((b >> 16) & 0xFF);
    gVendor[3] = (char)((b >> 24) & 0xFF);
    gVendor[4] = (char)(d & 0xFF);
    gVendor[5] = (char)((d >> 8) & 0xFF);
    gVendor[6] = (char)((d >> 16) & 0xFF);
    gVendor[7] = (char)((d >> 24) & 0xFF);
    gVendor[8] = (char)(c & 0xFF);
    gVendor[9] = (char)((c >> 8) & 0xFF);
    gVendor[10] = (char)((c >> 16) & 0xFF);
    gVendor[11] = (char)((c >> 24) & 0xFF);
    gVendor[12] = 0;

    /* CPUID.15H 给出 TSC 与晶体频率比例；CPUID.16H 给出基准频率。 */
    cpuid(0x15, 0, &a, &b, &c, &d);
    if (a != 0 && b != 0 && c != 0) {
        gTscHz = ((unsigned long long)c * (unsigned long long)b) / (unsigned long long)a;
    }
    if (gTscHz == 0) {
        cpuid(0x16, 0, &a, &b, &c, &d);
        if (a != 0) {
            gTscHz = (unsigned long long)a * 1000000ULL;
        }
    }
    if (gTscHz == 0) {
        gTscHz = 1000000000ULL;
    }

    __asm__ __volatile__("lfence");
    gTscStart = hyw_rdtsc();
}

unsigned long long hyw_rdtsc(void) {
    unsigned int lo, hi;
    __asm__ __volatile__("rdtsc" : "=a"(lo), "=d"(hi));
    return ((unsigned long long)hi << 32) | (unsigned long long)lo;
}

unsigned long long hyw_tsc_hz(void) {
    return gTscHz;
}

unsigned long long hyw_uptime_ms(void) {
    unsigned long long now = hyw_rdtsc();
    if (now < gTscStart || gTscHz == 0) {
        return 0;
    }
    return ((now - gTscStart) * 1000ULL) / gTscHz;
}

unsigned long long hyw_uptime_sec(void) {
    return hyw_uptime_ms() / 1000ULL;
}

unsigned int hyw_arch_cpu_vendor(char *out, unsigned int cap) {
    unsigned int i = 0;
    if (out == 0 || cap == 0) {
        return 0;
    }
    while (gVendor[i] != 0 && i + 1 < cap) {
        out[i] = gVendor[i];
        i++;
    }
    out[i] = 0;
    return i;
}

void hyw_arch_idt_get(void *out10) {
    IdtPtr p;
    unsigned char *o = (unsigned char *)out10;
    unsigned int i;
    __asm__ __volatile__("sidt %0" : "=m"(p));
    for (i = 0; i < sizeof(IdtPtr); i++) {
        o[i] = ((unsigned char *)&p)[i];
    }
}

void hyw_arch_idt_set(const void *in10) {
    IdtPtr p;
    const unsigned char *src = (const unsigned char *)in10;
    unsigned int i;
    for (i = 0; i < sizeof(IdtPtr); i++) {
        ((unsigned char *)&p)[i] = src[i];
    }
    __asm__ __volatile__("lidt %0" : : "m"(p));
}

void hyw_arch_idt_set_gate(unsigned char *idt, unsigned int vec,
                           unsigned long long handler,
                           unsigned short sel, unsigned char attr) {
    unsigned int o;
    if (idt == 0 || vec >= 256) {
        return;
    }
    o = vec * 16;
    idt[o + 0] = (unsigned char)(handler & 0xFF);
    idt[o + 1] = (unsigned char)((handler >> 8) & 0xFF);
    idt[o + 2] = (unsigned char)(sel & 0xFF);
    idt[o + 3] = (unsigned char)((sel >> 8) & 0xFF);
    idt[o + 4] = 0;
    idt[o + 5] = attr;
    idt[o + 6] = (unsigned char)((handler >> 16) & 0xFF);
    idt[o + 7] = (unsigned char)((handler >> 24) & 0xFF);
    idt[o + 8] = (unsigned char)((handler >> 32) & 0xFF);
    idt[o + 9] = (unsigned char)((handler >> 40) & 0xFF);
    idt[o + 10] = (unsigned char)((handler >> 48) & 0xFF);
    idt[o + 11] = (unsigned char)((handler >> 56) & 0xFF);
    idt[o + 12] = 0;
    idt[o + 13] = 0;
    idt[o + 14] = 0;
    idt[o + 15] = 0;
}

unsigned long long hyw_arch_cr3(void) {
    unsigned long long v;
    __asm__ __volatile__("mov %%cr3, %0" : "=r"(v));
    return v;
}

unsigned long long hyw_arch_cr4(void) {
    unsigned long long v;
    __asm__ __volatile__("mov %%cr4, %0" : "=r"(v));
    return v;
}

void hyw_arch_set_cr3(unsigned long long v) {
    __asm__ __volatile__("mov %0, %%cr3" : : "r"(v) : "memory");
}

void hyw_arch_set_cr4(unsigned long long v) {
    __asm__ __volatile__("mov %0, %%cr4" : : "r"(v) : "memory");
}

void hyw_arch_halt(void) {
    for (;;) {
        __asm__ __volatile__("cli; hlt");
    }
}