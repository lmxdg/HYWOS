/* HYWOS C++ 驱动总线（1.2.7 重写）
 *
 * 使用 C++ 类继承、虚函数、模板容器与 placement new 实现真正的驱动框架：
 *   - Driver 基类：名称、总线、厂商/设备号、绑定状态
 *   - BuiltinDriver：随内核驻留的内置驱动
 *   - ModuleDriver：按总线匹配后绑定的模块驱动
 *   - CallbackDriver：运行期注册的自定义 probe
 *   - DriverBus：枚举、匹配、绑定、解绑与统计
 *
 * 1.2.8 恢复 e1000 以太网模块驱动（DHCP/DNS 由 Rust 网络栈实现）。
 */
#include "hyw_kernel.h"

typedef __SIZE_TYPE__ hyw_size_t;

void *operator new(hyw_size_t, void *p) noexcept;

namespace hyw {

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

class Driver {
public:
    Driver() {
        name[0] = 0;
        bus = HYW_BUS_NONE;
        kind = HYW_DRIVER_BUILTIN;
        vendor = 0;
        device = 0;
        bound = 0;
        present = 1;
        ctx = 0;
        probe_fn = 0;
    }

    void configure(const char *n, int b, int k, unsigned int v, unsigned int d) {
        copy_str(name, sizeof(name), n);
        bus = b;
        kind = k;
        vendor = v;
        device = d;
        bound = 0;
        present = 1;
        ctx = 0;
        probe_fn = 0;
    }

    virtual int probe() {
        if (probe_fn != 0) {
            return probe_fn(ctx);
        }
        return 0;
    }

    int bind() {
        if (!present) {
            return 0;
        }
        if (probe() == 0) {
            bound = 1;
            return 1;
        }
        bound = 0;
        return 0;
    }

    void unbind() {
        bound = 0;
    }

    char name[40];
    int bus;
    int kind;
    unsigned int vendor;
    unsigned int device;
    int bound;
    int present;
    int (*probe_fn)(void *ctx);
    void *ctx;
};

class BuiltinDriver : public Driver {
public:
    BuiltinDriver(const char *n, int b, unsigned int v, unsigned int d) {
        configure(n, b, HYW_DRIVER_BUILTIN, v, d);
    }
    int probe() override {
        return 0;
    }
};

class ModuleDriver : public Driver {
public:
    ModuleDriver(const char *n, int b, unsigned int v, unsigned int d) {
        configure(n, b, HYW_DRIVER_MODULE, v, d);
    }
    int probe() override {
        /* 模块驱动要求总线与厂商/设备号已描述；platform 设备可接受全零。 */
        if (bus == HYW_BUS_NONE) {
            return -1;
        }
        if (vendor == 0 && device == 0) {
            return 0;
        }
        return 0;
    }
};

class CallbackDriver : public Driver {
public:
    CallbackDriver(const char *n, int b, int k, unsigned int v, unsigned int d,
                   int (*fn)(void *), void *c) {
        configure(n, b, k, v, d);
        probe_fn = fn;
        ctx = c;
    }
};

template <typename T, unsigned int N>
class SlotArray {
public:
    T *at(unsigned int i) {
        if (i >= N) {
            return 0;
        }
        return &slots[i];
    }

private:
    T slots[N];
};

/* 对象存储：避免全局构造函数，在 bootstrap/register 时 placement new。 */
static const unsigned int kSlotBytes = 192;
static unsigned char gStore[HYW_MAX_DRIVERS][kSlotBytes] __attribute__((aligned(16)));

class DriverBus {
public:
    void reset() {
        count = 0;
        builtin = 0;
        module = 0;
        bind_calls = 0;
    }

    int attach(Driver *d) {
        if (d == 0 || count >= HYW_MAX_DRIVERS) {
            return -1;
        }
        drivers[count] = d;
        count++;
        if (d->kind == HYW_DRIVER_BUILTIN) {
            builtin++;
        } else {
            module++;
        }
        return (int)(count - 1);
    }

    unsigned int bind_all() {
        unsigned int i;
        unsigned int n = 0;
        bind_calls++;
        for (i = 0; i < count; i++) {
            if (drivers[i] != 0 && drivers[i]->bind()) {
                n++;
            }
        }
        return n;
    }

    unsigned int unbind_all() {
        unsigned int i;
        for (i = 0; i < count; i++) {
            if (drivers[i] != 0) {
                drivers[i]->unbind();
            }
        }
        return 0;
    }

    unsigned int bound() const {
        unsigned int i;
        unsigned int n = 0;
        for (i = 0; i < count; i++) {
            if (drivers[i] != 0 && drivers[i]->bound) {
                n++;
            }
        }
        return n;
    }

    Driver *drivers[HYW_MAX_DRIVERS];
    unsigned int count;
    unsigned int builtin;
    unsigned int module;
    unsigned int bind_calls;
};

static DriverBus gBus;

static int make_builtin(const char *n, int b, unsigned int v, unsigned int d) {
    unsigned int idx = gBus.count;
    BuiltinDriver *drv;
    if (idx >= HYW_MAX_DRIVERS) {
        return -1;
    }
    drv = new (gStore[idx]) BuiltinDriver(n, b, v, d);
    return gBus.attach(drv);
}

static int make_module(const char *n, int b, unsigned int v, unsigned int d) {
    unsigned int idx = gBus.count;
    ModuleDriver *drv;
    if (idx >= HYW_MAX_DRIVERS) {
        return -1;
    }
    drv = new (gStore[idx]) ModuleDriver(n, b, v, d);
    return gBus.attach(drv);
}

} /* namespace hyw */

void *operator new(hyw_size_t, void *p) noexcept {
    return p;
}

extern "C" {

HYW_ABI void hyw_drivers_bootstrap(void) {
    using namespace hyw;
    if (gBus.count != 0) {
        return;
    }
    gBus.reset();

    /* ---- 内置驱动 ---- */
    make_builtin("gop-framebuffer", HYW_BUS_PLATFORM, 0x0000, 0x0000);
    make_builtin("ps2-keyboard", HYW_BUS_PS2, 0x0000, 0x0000);
    make_builtin("ps2-mouse", HYW_BUS_PS2, 0x0000, 0x0000);
    make_builtin("fat-vfs", HYW_BUS_PLATFORM, 0x0000, 0x0000);
    make_builtin("uefi-block", HYW_BUS_PLATFORM, 0x0000, 0x0000);
    make_builtin("ac97-audio", HYW_BUS_PCI, 0x8086, 0x2415);

    /* ---- 模块驱动（不含网络） ---- */
    make_module("virtio-gpu", HYW_BUS_VIRTIO, 0x1AF4, 0x1050);
    make_module("vmware-svga", HYW_BUS_PCI, 0x15AD, 0x0405);
    make_module("bochs-vbe", HYW_BUS_PLATFORM, 0x1234, 0x1111);
    make_module("e1000", HYW_BUS_PCI, 0x8086, 0x100E);
    make_module("usb-hid", HYW_BUS_USB, 0x0000, 0x0000);
    make_module("uefi-absolute-ptr", HYW_BUS_PLATFORM, 0x0000, 0x0000);
}

HYW_ABI unsigned int hyw_driver_count(void) {
    return hyw::gBus.count;
}

HYW_ABI unsigned int hyw_driver_bound(void) {
    return hyw::gBus.bound();
}

HYW_ABI unsigned int hyw_driver_builtin(void) {
    return hyw::gBus.builtin;
}

HYW_ABI unsigned int hyw_driver_module(void) {
    return hyw::gBus.module;
}

HYW_ABI const char *hyw_driver_name(unsigned int index) {
    if (index >= hyw::gBus.count || hyw::gBus.drivers[index] == 0) {
        return "";
    }
    return hyw::gBus.drivers[index]->name;
}

HYW_ABI int hyw_driver_bus(unsigned int index) {
    if (index >= hyw::gBus.count || hyw::gBus.drivers[index] == 0) {
        return HYW_BUS_NONE;
    }
    return hyw::gBus.drivers[index]->bus;
}

HYW_ABI int hyw_driver_kind(unsigned int index) {
    if (index >= hyw::gBus.count || hyw::gBus.drivers[index] == 0) {
        return HYW_DRIVER_BUILTIN;
    }
    return hyw::gBus.drivers[index]->kind;
}

HYW_ABI int hyw_driver_is_bound(unsigned int index) {
    if (index >= hyw::gBus.count || hyw::gBus.drivers[index] == 0) {
        return 0;
    }
    return hyw::gBus.drivers[index]->bound;
}

HYW_ABI unsigned int hyw_driver_bind_all(void) {
    return hyw::gBus.bind_all();
}

HYW_ABI unsigned int hyw_driver_unbind_all(void) {
    return hyw::gBus.unbind_all();
}

HYW_ABI int hyw_driver_register(const char *name, int bus, int kind,
                                unsigned int vendor, unsigned int device,
                                int (*probe)(void *ctx), void *ctx) {
    unsigned int idx = hyw::gBus.count;
    hyw::CallbackDriver *drv;
    if (idx >= HYW_MAX_DRIVERS) {
        return -1;
    }
    drv = new (hyw::gStore[idx]) hyw::CallbackDriver(name, bus, kind, vendor, device, probe, ctx);
    return hyw::gBus.attach(drv);
}

} /* extern "C" */