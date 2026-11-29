# HYWOS 1.2.7

HYWOS 是一个面向 x86_64 的桌面操作系统。1.2.7 起，**内核完全由 C/C++ 实现**，
Rust 只负责桌面合成器、窗口、任务栏与应用（UI 层）。支持 **UEFI 与 BIOS 双引导**。

- 开发方：**MEMZ-LMXDG**
- 许可：MIT
- 架构：x86_64
- 引导：UEFI（BOOTX64.EFI）+ BIOS（El Torito）
- 版本：**1.2.7**

## 1.2.7 变更

- **内核全面重写为 C/C++**：架构初始化、TSC 时基、COM1 串口、IDT/CR 访问、
  4 MiB 内核堆、协作调度器、系统调用注册表、子系统状态机、自检与诊断、
  C++ 驱动总线全部由 `kernel/` 实现；`memcpy/memset/memmove/memcmp/strlen`
  等运行时原语也由 C 内核提供。
- **Rust 仅保留 UI**：GOP 合成、窗口管理、任务栏、控制中心、应用套件与
  环形缓冲区输入仍在 Rust；内核策略通过 FFI（ms_abi）调用。
- **移除网络模块**：删除自研网卡驱动、TCP/IP 栈与固件 HTTP 封装，
  驱动总线不再注册 e1000/e1000e/RTL8139/virtio-net/SNP。
- **保留网络相关应用**：浏览器、邮件、信息、天气、商店、AI 助手、更新器
  保留完整离线界面；需要网络的操作会明确提示“网络模块已移除”。
- **离线更新**：只扫描 `\updates\*.updpkg` 与缓存更新包，不再访问 GitHub API。

## 特性

- **C/C++ 内核核心**
  - `kernel/core/arch.c`：CPUID、TSC 时基、COM1 串口、IDT/CR 寄存器访问
  - `kernel/core/memory.c`：4 MiB 首次适配内核堆、内存原语、堆自检
  - `kernel/core/sched.c`：16 槽协作调度器、优先级轮转与上下文切换计数
  - `kernel/core/syscall.c`：24 槽系统调用注册表与统一分发
  - `kernel/core/hybrid_kernel.c`：子系统状态机、能力位、秘密槽、自检、诊断
  - `kernel/core/driver_bus.cpp`：C++ 继承/虚函数/模板/placement new 驱动框架
- **C++ 驱动总线**：builtin + module 两类驱动，支持枚举、probe、绑定/解绑、
  运行期注册与统计。
- **Rust 桌面**：顶部任务栏、开始菜单、窗口管理、桌面图标、壁纸、
  控制中心（亮度/音量/电源）、设置中心、显示缩放与分辨率切换。
- **应用套件**：终端、文件、设置、应用商店、关于本机、浏览器、邮件、照片、
  音乐、日历、计算器、备忘录、地图、时钟、相机、视频、通讯录、天气、信息、
  安全中心、HYWOffice、AI 助手。
- **HYWOffice**：打开 txt/doc/docx/ppt/pptx 文本预览，支持 TXT 编辑。
- **系统能力**：用户密码与启动锁屏、音量、亮度、软关机/软重启、
  显示缩放与分辨率切换。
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
       │    ├─ 核心：子系统状态机 / 能力位 / 自检 / 诊断
       │    └─ C++ 驱动总线：builtin + module / probe / bind / unbind
       └─ Rust UI（src/）
            ├─ 图形合成、窗口、任务栏、控制中心
            ├─ 输入、存储、音频、电源与硬件探测
            └─ 应用套件（apps/）
```

- 内核导出函数使用 `ms_abi`，Rust 以 `extern "efiapi"` 调用。
- 子系统固定 8 项：Kernel Core、Video、Input、Storage、Audio、UI、Ring3、Updates。
- 用户态：Ring3 程序通过 `int 0x80` 进入内核，由 C 内核的 syscall 表分发。

## 目录

```
kernel/          C/C++ 内核核心、架构层、内存、调度、系统调用与驱动总线
boot/bios/       BIOS El Torito 引导扇区
src/             Rust UI、硬件探测与应用
  apps/          应用实现（含 office.rs、ai.rs）
  gfx.rs         图形合成（含逻辑帧缓冲缩放）
  ui.rs          桌面、任务栏、控制中心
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

推荐 QEMU 11 或更新版本。先构建 UEFI 内核，再运行：

```sh
cargo build --release --target x86_64-unknown-uefi
sh tools/run-qemu.sh
```

脚本会创建 64 MiB FAT32 ESP 镜像并启动 QEMU（OVMF 固件）。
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
  -drive if=pflash,format=raw,readonly=on,file=/path/to/OVMF_CODE_4M.fd \
  -drive if=pflash,format=raw,file=/path/to/OVMF_VARS_4M.fd \
  -cdrom build/hywos.iso -boot d
```

BIOS（SeaBIOS，无需 OVMF）：

```sh
qemu-system-x86_64 -M pc -m 256 -vga std \
  -cdrom build/hywos.iso -boot d
```

## 快捷键

- `F2` / Print Screen：截屏
- `F4`：关闭当前窗口
- `F11`：切换最大化
- `Super` / `0`：开始菜单
- `W`：终端
- 设置 → 系统：音量、亮度、缩放、分辨率、重启、关机
- 任务栏右侧：控制中心（亮度/音量/电源）

## 边界

- docx/pptx 仅提取正文文本，不保留排版、图片与表格。
- doc/ppt 为二进制兼容文本提取。
- 网络模块已移除；在线网页、在线 AI、在线更新不可用，应用保留离线界面。
- AI 助手保留配置界面，但无法发起在线请求。
- UHCI/xHCI 完整驱动与 SMP AP 实际启动尚未实现。
- 分辨率与缩放运行时可切换；窗口状态在切换时会重置。

## 许可

MIT License。开发者：MEMZ-LMXDG。