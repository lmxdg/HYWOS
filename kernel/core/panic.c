/* HYWOS 内核崩溃处理（C 实现） */
#include "hyw_kernel.h"

void hyw_kernel_panic(const char *msg) {
    hyw_serial_init();
    hyw_serial_write("\n*** HYWOS KERNEL PANIC ***\n");
    if (msg != 0) {
        hyw_serial_write(msg);
        hyw_serial_write("\n");
    }
    hyw_serial_write("system halted\n");
    hyw_arch_halt();
}