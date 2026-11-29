# HYWOS 1.2.8

HYWOS 是一个面向 x86_64 的桌面操作系统，采用 **C/C++ 内核 + Rust UI**，
支持 **UEFI 与 BIOS 双引导**。1.2.8 重新引入 Intel e1000 以太网、DHCP 动态地址
分配与 DNS 解析，并将桌面界面全面重写为 **Aurora 2.0**。

- 开发方：**MEMZ-LMXDG**
- 许可：MIT
- 架构：x86_64
- 引导：UEFI（BOOTX64.EFI）+ BIOS（El Torito）
- 版本：**1.2.8**

## 1.2.8 变更

- **e1000 以太网驱动**：Intel 82540EM / 82574L 兼容，PCI 枚举、MMIO 寄存器、
  TX/RX 描述符环、链路状态与收发包统计。
- **DHCP 动态地址分配**：DISCOVER / OFFER / REQUEST / ACK，自动配置 IP、掩码、
  网关与 DNS；失败时自动重试一次。
- **DNS A 记录解析**：UDP 查询 DHCP 下发的 DNS 服务器，支持域名到 IPv4 地址。
- **Aurora 2.0 UI 全面重写**：顶部胶囊状态栏、底部悬浮 Dock、全新启动器、
  玻璃控制中心、左侧交通灯窗口标题栏、新桌面图标与新壁纸。
- **网络子系统恢复**：C 内核重新登记 Network 子系统，C++ 驱动总线注册 e1000。
- 版本号统一升级到 **1.2.8**。

## 特性

- **C/C++ 内核核心**
  - `kernel/core/arch.c`：CPUID、TSC 时基、COM1 串口、IDT/CR 寄存器访问
  - `kernel/core/memory.c`：4 MiB 首次适配内核堆、内存原语、堆自检
  - `kernel/core/sched.c`：16 槽协作调度器、优先级轮转与上下文切换计数
  - `kernel/core/syscall.c`：24 槽系统调用注册表与统一分发
  - `kernel/core/hybrid_kernel.c`：9 个子系统状态机、能力位、自检、诊断、秘密槽
  - `kernel/core/driver_bus.cpp`：C++ 继承/虚函数/模板/placement new 驱动框架
- **网络**：e1000 驱动、ARP、DHCP 客户端、DNS 解析、ICMP ping。
- **Aurora 2.0 桌面**：顶部状态栏、底部 Dock、启动器、控制中心、窗口管理、
  桌面图标、5 套全新壁纸、显示缩放与分辨率切换。
- **应用套件**：终端、文件、设置、应用商店、关于本机、浏览器、邮件、照片、
  音乐、日历、计算器、备忘录、地图、时钟、相机、视频、通讯录、天气、信息、
  安全中心、HYWOffice、AI 助手。
- **HYWOffice**：打开 txt/doc/docx/ppt/pptx 文本预览，支持 TXT 编辑。
- **系统能力**：用户密码与启动锁屏、音量、亮度、软关机/软重启。
- **安装程序**：隐私政策与用户许可协议、磁盘选择、FAT16 引导分区创建。
- **更新**：`.updpkg` 内核更新包与离线检测。

## 架构

```
UEFI/BIOS
  └─ BOOTX64.EFI / bios.img
       ├─ C/C++ 内核（kernel/）
       │    ├─ 架构：CPUID / TSC / 串口 / IDT / CR
       │    ├─ 内存：4 MiB 首次适配内核堆
       │    ├─ 调度：16 槽协作轮转调度器
       │    ├─ 系统调用：24 槽注册表与分发
       │    ├─ 核心：9 个子系统 / 能力位 / 自检 / 诊断
       │    └─ C++ 驱动总线：builtin + module / probe / bind / unbind
       └─ Rust（src/）
            ├─ Aurora 2.0 合成器、窗口、状态栏、Dock、控制中心
            ├─ e1000 驱动、DHCP/DNS、输入/存储/音频/电源
            └─ 应用套件（apps/）
```

- 内核导出函数使用 `ms_abi`，Rust 以 `extern "efiapi"` 调用。
- 子系统固定 9 项：Kernel Core、Video、Input、Storage、Network、Audio、UI、Ring3、Updates。
- 用户态：Ring3 程序通过 `int 0x80` 进入内核，由 C 内核的 syscall 表分发。

## 目录

```
kernel/          C/C++ 内核核心、架构、内存、调度、系统调用与驱动总线
boot/bios/       BIOS El Torito 引导扇区
src/             Rust UI、硬件探测、e1000/DHCP/DNS 与应用
  apps/          应用实现（含 office.rs、ai.rs）
  gfx.rs         图形合成（含逻辑帧缓冲缩放）
  ui.rs          Aurora 2.0 桌面、状态栏、Dock、控制中心
  net.rs         Intel e1000 以太网驱动
  netstack.rs    ARP / DHCP / DNS
  fs.rs          FAT16/FAT32 与 VFS
docs/screenshots 截图
tools/           ISO / ESP 构建与 QEMU 运行脚本
build.rs         C/C++ 交叉编译与链接
```

## 构建

依赖：

- Rust 稳定版 + `x86_64-unknown-uefi` target
- C/C++ 交叉编译器（clang，或 x86_64 交叉 gcc）
- `nasm`、`xorriso`、`mtools`、`dosfstools`（构建 ISO 时需要）

```sh
rustup target add x86_64-unknown-uefi
cargo build --release --target x86_64-unknown-uefi
sh tools/mkiso.sh
```

`build.rs` 会自动收集 `kernel/core/*.c` 与 `kernel/core/*.cpp`，交叉编译为
x86_64 COFF 对象并链接进 UEFI 映像。aarch64 构建机自动使用
`clang --target=x86_64-pc-windows-msvc`。

产物：

- `build/hywos.iso`：UEFI + BIOS 双引导安装镜像
- `build/esp/EFI/BOOT/BOOTX64.EFI`：可直接放入 ESP 的内核
- `build/bios.img`：BIOS El Torito 引导扇区
- `build/hywos-<版本>.updpkg`：更新包

## 在 QEMU 中运行

推荐 QEMU 11 或更新版本。脚本会创建 64 MiB 可写 FAT32 ESP，并挂载
QEMU user networking 的 **e1000** 网卡，DHCP 由 QEMU 内置服务器提供：

```sh
cargo build --release --target x86_64-unknown-uefi
sh tools/run-qemu.sh
```

可通过环境变量覆盖：

```sh
OVMF_CODE=/path/to/OVMF_CODE_4M.fd \
OVMF_VARS=/path/to/OVMF_VARS_4M.fd \
QEMU_BIN=qemu-system-x86_64 \
sh tools/run-qemu.sh
```

也可以直接使用 ISO：

```sh
sh tools/mkiso.sh
qemu-system-x86_64 -M q35 -m 512 -smp 2 -vga std \
  -netdev user,id=n0 -device e1000,netdev=n0 \
  -drive if=pflash,format=raw,readonly=on,file=/path/to/OVMF_CODE_4M.fd \
  -drive if=pflash,format=raw,file=/path/to/OVMF_VARS_4M.fd \
  -cdrom build/hywos.iso -boot d
```

BIOS（SeaBIOS，无需 OVMF）：

```sh
qemu-system-x86_64 -M pc -m 256 -vga std \
  -netdev user,id=n0 -device e1000,netdev=n0 \
  -cdrom build/hywos.iso -boot d
```

进入终端后可验证：

```text
net                     # e1000 链路、MAC、DHCP 地址、收发包
dhcp                    # 重新执行 DHCP
resolve example.com     # DNS A 记录
ping 10.0.2.2           # ARP/ICMP
```

## 快捷键

- `F1`：应用启动器
- `F2` / Print Screen：截屏
- `F3`：控制中心
- `F4`：关闭当前窗口
- `F11`：切换最大化
- `Super` / `0`：开始菜单
- `W`：终端
- 设置 → 系统：音量、亮度、缩放、分辨率、重启、关机
- 顶部右侧：控制中心（亮度/音量/网络/电源）

## 边界

- docx/pptx 仅提取正文文本，不保留排版、图片与表格。
- doc/ppt 为二进制兼容文本提取。
- 网络只实现到 ARP、DHCP 与 DNS；TCP/HTTP/HTTPS 尚未实现。
- 浏览器、AI 助手与在线更新保留离线界面。
- UHCI/xHCI 完整驱动与 SMP AP 实际启动尚未实现。
- 分辨率与缩放运行时可切换；窗口状态在切换时会重置。

## 许可

MIT License。开发者：MEMZ-LMXDG。