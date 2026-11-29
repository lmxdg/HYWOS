/* HYWOS 内核堆与内存原语（C 实现）
 *
 * UEFI 已经把物理内存准备好，内核在自身 BSS 中维护一个 4 MiB 的托管堆，
 * 供 C++ 驱动总线、诊断对象和内核服务使用。同时提供编译器需要的 mem* 原语，
 * Rust 侧不再导出这些符号。
 */
#include "hyw_kernel.h"

#define HYW_POOL_BYTES (4ULL * 1024ULL * 1024ULL)
#define HYW_ALIGN 16ULL
#define HYW_BLOCK_MAGIC 0x48595742u

typedef struct HywBlock {
    unsigned long long size;
    struct HywBlock *next;
    unsigned int free;
    unsigned int magic;
} HywBlock;

#define HYW_HDR ((sizeof(HywBlock) + HYW_ALIGN - 1) & ~(HYW_ALIGN - 1))

static unsigned char gPool[HYW_POOL_BYTES] __attribute__((aligned(16)));
static HywBlock *gHead = 0;
static unsigned long long gUsed = 0;
static unsigned long long gPeak = 0;
static unsigned long long gAllocs = 0;
static unsigned long long gFrees = 0;
static int gHeapReady = 0;

static unsigned long long align_up(unsigned long long v, unsigned long long a) {
    return (v + a - 1) & ~(a - 1);
}

void *memcpy(void *dst, const void *src, unsigned long long n) {
    unsigned char *d = (unsigned char *)dst;
    const unsigned char *s = (const unsigned char *)src;
    unsigned long long i = 0;
    while (i + 8 <= n) {
        *(unsigned long long *)(d + i) = *(const unsigned long long *)(s + i);
        i += 8;
    }
    while (i < n) {
        d[i] = s[i];
        i++;
    }
    return dst;
}

void *memmove(void *dst, const void *src, unsigned long long n) {
    unsigned char *d = (unsigned char *)dst;
    const unsigned char *s = (const unsigned char *)src;
    if (d == s || n == 0) {
        return dst;
    }
    if (d < s) {
        unsigned long long i = 0;
        while (i < n) {
            d[i] = s[i];
            i++;
        }
    } else {
        unsigned long long i = n;
        while (i > 0) {
            i--;
            d[i] = s[i];
        }
    }
    return dst;
}

void *memset(void *dst, int c, unsigned long long n) {
    unsigned char *d = (unsigned char *)dst;
    unsigned char v = (unsigned char)c;
    unsigned long long i = 0;
    unsigned long long w = (unsigned long long)v * 0x0101010101010101ULL;
    while (i + 8 <= n) {
        *(unsigned long long *)(d + i) = w;
        i += 8;
    }
    while (i < n) {
        d[i] = v;
        i++;
    }
    return dst;
}

int memcmp(const void *a, const void *b, unsigned long long n) {
    const unsigned char *x = (const unsigned char *)a;
    const unsigned char *y = (const unsigned char *)b;
    unsigned long long i = 0;
    while (i < n) {
        if (x[i] != y[i]) {
            return (int)x[i] - (int)y[i];
        }
        i++;
    }
    return 0;
}

int bcmp(const void *a, const void *b, unsigned long long n) {
    return memcmp(a, b, n);
}

unsigned long long strlen(const char *s) {
    unsigned long long n = 0;
    if (s == 0) {
        return 0;
    }
    while (s[n] != 0) {
        n++;
    }
    return n;
}

void hyw_heap_init(void) {
    if (gHeapReady) {
        return;
    }
    gHeapReady = 1;
    gHead = (HywBlock *)gPool;
    gHead->size = HYW_POOL_BYTES - HYW_HDR;
    gHead->next = 0;
    gHead->free = 1;
    gHead->magic = HYW_BLOCK_MAGIC;
    gUsed = 0;
    gPeak = 0;
    gAllocs = 0;
    gFrees = 0;
}

static void account_alloc(unsigned long long size) {
    gUsed += size + HYW_HDR;
    if (gUsed > gPeak) {
        gPeak = gUsed;
    }
    gAllocs++;
}

void *hyw_kmalloc(unsigned long long size) {
    HywBlock *b;
    unsigned long long need;
    if (!gHeapReady) {
        hyw_heap_init();
    }
    if (size == 0) {
        return 0;
    }
    need = align_up(size, HYW_ALIGN);
    if (need > HYW_POOL_BYTES / 2) {
        return 0;
    }
    b = gHead;
    while (b != 0) {
        if (b->free && b->size >= need) {
            unsigned long long rest = b->size - need;
            if (rest >= HYW_HDR + HYW_ALIGN) {
                HywBlock *nb = (HywBlock *)((unsigned char *)b + HYW_HDR + need);
                nb->size = rest - HYW_HDR;
                nb->next = b->next;
                nb->free = 1;
                nb->magic = HYW_BLOCK_MAGIC;
                b->next = nb;
                b->size = need;
            }
            b->free = 0;
            account_alloc(b->size);
            return (unsigned char *)b + HYW_HDR;
        }
        b = b->next;
    }
    return 0;
}

void *hyw_kcalloc(unsigned long long n, unsigned long long size) {
    unsigned long long total;
    void *p;
    if (n != 0 && size > (~0ULL) / n) {
        return 0;
    }
    total = n * size;
    p = hyw_kmalloc(total);
    if (p != 0) {
        memset(p, 0, total);
    }
    return p;
}

void hyw_kfree(void *p) {
    HywBlock *b;
    if (p == 0) {
        return;
    }
    b = gHead;
    while (b != 0) {
        if ((void *)((unsigned char *)b + HYW_HDR) == p) {
            if (b->free) {
                return;
            }
            b->free = 1;
            if (b->size + HYW_HDR <= gUsed) {
                gUsed -= b->size + HYW_HDR;
            } else {
                gUsed = 0;
            }
            gFrees++;
            /* 合并相邻空闲块。 */
            b = gHead;
            while (b != 0 && b->next != 0) {
                if (b->free && b->next->free) {
                    b->size += HYW_HDR + b->next->size;
                    b->next = b->next->next;
                } else {
                    b = b->next;
                }
            }
            return;
        }
        b = b->next;
    }
}

void hyw_heap_stats(HywHeapStats *out) {
    if (out == 0) {
        return;
    }
    out->total = HYW_POOL_BYTES;
    out->used = gUsed;
    out->free_bytes = HYW_POOL_BYTES > gUsed ? HYW_POOL_BYTES - gUsed : 0;
    out->peak = gPeak;
    out->allocs = gAllocs;
    out->frees = gFrees;
}

int hyw_heap_selftest(void) {
    unsigned char *a;
    unsigned char *b;
    unsigned long long i;
    a = (unsigned char *)hyw_kmalloc(64);
    b = (unsigned char *)hyw_kmalloc(4096);
    if (a == 0 || b == 0) {
        if (a != 0) {
            hyw_kfree(a);
        }
        if (b != 0) {
            hyw_kfree(b);
        }
        return 1;
    }
    for (i = 0; i < 64; i++) {
        a[i] = (unsigned char)i;
    }
    for (i = 0; i < 64; i++) {
        if (a[i] != (unsigned char)i) {
            hyw_kfree(a);
            hyw_kfree(b);
            return 2;
        }
    }
    memset(b, 0xA5, 4096);
    if (b[0] != 0xA5 || b[4095] != 0xA5) {
        hyw_kfree(a);
        hyw_kfree(b);
        return 3;
    }
    hyw_kfree(a);
    hyw_kfree(b);
    return 0;
}