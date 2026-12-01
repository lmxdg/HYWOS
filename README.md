# HYWOS 1.3.0

本系统因开发者个人原因已停更归档喵！

HYWOS 是一个面向 x86_64 的桌面操作系统，采用 **C/C++ 内核 + Rust UI**，
支持 **UEFI 与 BIOS 双引导**。1.3.0 重绘全部应用图标，引入桌面过渡动画（窗口开合缩放、启动器滑入、
控制中心渐入、Dock 弹性悬停），并实现**系统在线更新**：通过
`github.com/.../releases/latest` 重定向获取最新版本号，与本地版本对比，
支持直接从 GitHub Release 下载 `.updpkg` 并应用。

- 开发方：**MEMZ-LMXDG**
- 许可：MIT
- 架构：x86_64
- 引导：UEFI（BOOTX64.EFI）+ BIOS（El Torito）
- 版本：**1.3.0**

## 1.3.0 变更

- **全部图标重绘**：新的 Aurora 3.0 图标语言——深色双层底板、顶部高光、
  统一白色细线符号，22 个应用图标全部重新设计。
- **桌面过渡动画**：窗口打开缩放渐入、关闭/最小化收缩、启动器上滑淡入、
  控制中心下滑渐入、Dock 图标弹性悬停。
- **系统在线更新**：`update` 命令与设置页通过 GitHub `releases/latest`
  302 重定向解析最新版本号（不受 API 匿名限流），与本地版本比较；
  发现新版本可直接下载 `.updpkg` 并应用。
- **TCP 接收队列**：新增 16 KiB TCP 接收缓冲队列，等待 ACK/轮询时不再
  丢弃到达的数据段，修复大响应（>4 KiB）HTTPS 请求挂起问题。
- **TCP 握手重传**：SYN 超时自动重传；DNS 查询失败自动重试一次。
- 版本号统一升级到 **1.3.0**。

- **TCP 客户端**：三次握手、序列号/确认号、窗口、FIN/RST 与分段收发。
- **HTTP 客户端**：自研 TCP 栈上的 `http://` GET 请求与响应解析。
- **HTTPS 客户端**：静态链接 BearSSL 0.6，TLS 1.2 + 系统 CA 信任锚 +
  服务器名称校验；支持 GET/POST、SNI、证书链验证和 chunked 响应。
- **应用恢复在线**：浏览器可加载 http/https 页面；AI 助手可请求 HTTPS
  OpenAI 兼容接口；更新器恢复 GitHub Releases 在线检测。
- **TCP 接收缓冲**：16 KiB TLS 接收缓冲修复分片读取丢包问题。
- **Aurora 2.0 UI**：沿用 1.2.8 的顶部状态栏、底部 Dock、启动器、控制中心与
  交通灯窗口，版本信息升级到 1.2.9。
- **网络状态**：顶部状态栏与控制中心显示 e1000、DHCP 地址和 DNS。

## 特性

- **C/C++ 内核核心**
  - `kernel/core/arch.c`：CPUID、TSC 时基、COM1 串口、IDT/CR 寄存器访问
  - `kernel/core/memory.c`：4 MiB 首次适配内核堆、内存原语、堆自检
  - `kernel/core/sched.c`：16 槽协作调度器、优先级轮转与切换计数
  - `kernel/core/syscall.c`：24 槽系统调用注册表与统一分发
  - `kernel/core/hybrid_kernel.c`：9 个子系统状态机、能力位、自检、诊断
  - `kernel/core/driver_bus.cpp`：C++ 继承/虚函数/模板/placement new 驱动框架
- **网络**
  - Intel e1000（82540EM/82574L）PCI/MMIO/TX-RX 驱动
  - ARP、DHCP、DNS、ICMP
  - 自研 TCP 客户端与明文 HTTP
  - BearSSL TLS 1.2 HTTPS（系统 CA 信任锚）
- **Aurora 2.0 桌面**：顶部状态栏、底部 Dock、启动器、控制中心、窗口管理、
  桌面图标、5 套壁纸、显示缩放与分辨率切换。
- **应用套件**：终端、文件、设置、应用商店、关于本机、浏览器、邮件、照片、
  音乐、日历、计算器、备忘录、地图、时钟、相机、视频、通讯录、天气、信息、
  安全中心、HYWOffice、AI 助手。
- **HYWOffice**：打开 txt/doc/docx/ppt/pptx 文本预览，支持 TXT 编辑。
- **系统能力**：用户密码与启动锁屏、音量、亮度、软关机/软重启。
- **安装程序**：隐私政策与用户许可协议、磁盘选择、FAT16 引导分区创建。
- **更新**：在线 GitHub Releases 检测 + 离线 `.updpkg` 回退。

## 架构

```
UEFI/BIOS
  └─ BOOTX64.EFI / bios.img
       ├─ C/C++ 内核（kernel/）
       │    ├─ 架构、4 MiB 内核堆、协作调度、系统调用、子系统与驱动总线
       │    ├─ C++ 驱动总线：e1000 / GOP / PS-2 / FAT VFS / AC'97 ...
       │    └─ BearSSL TLS 客户端（kernel/third_party/bearssl）
       └─ Rust（src/）
            ├─ Aurora 2.0 合成器、窗口、状态栏、Dock、控制中心
            ├─ e1000 驱动、ARP/DHCP/DNS/TCP/HTTP、输入/存储/音频/电源
            └─ 应用套件（apps/）
```

- 内核导出函数使用 `ms_abi`，Rust 以 `extern "efiapi"` 调用。
- 子系统固定 9 项：Kernel Core、Video、Input、Storage、Network、Audio、UI、Ring3、Updates。
- TLS 传输层复用自研 TCP；HTTPS 不依赖 UEFI 固件 HTTP/TLS 驱动。

## 目录

```
kernel/                    C/C++ 内核核心、网络与驱动总线
kernel/third_party/bearssl BearSSL 0.6 TLS 实现与 CA 信任锚
boot/bios/                 BIOS El Torito 引导扇区
src/                       Rust UI、硬件探测、e1000/TCP/HTTP 与应用
  apps/                    应用实现（含 office.rs、ai.rs）
  ui.rs                    Aurora 2.0 桌面
  net.rs                   Intel e1000 驱动
  netstack.rs              ARP / DHCP / DNS / TCP / HTTP / HTTPS 桥接
  http.rs                  HTTP/HTTPS 统一入口
tools/                     ISO / ESP 构建与 QEMU 运行脚本
build.rs                   C/C++ 与 BearSSL 交叉编译链接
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

`build.rs` 会自动收集 `kernel/core/*.c`、`kernel/core/*.cpp` 与
`kernel/third_party/bearssl/src/**/*.c`，交叉编译为 x86_64 COFF 并链接进
UEFI 映像。aarch64 构建机自动使用 `clang --target=x86_64-pc-windows-msvc`。

产物：

- `build/hywos.iso`：UEFI + BIOS 双引导安装镜像
- `build/esp/EFI/BOOT/BOOTX64.EFI`：可直接放入 ESP 的内核
- `build/bios.img`：BIOS El Torito 引导扇区
- `build/hywos-<版本>.updpkg`：更新包

## 在 QEMU 中运行

推荐 QEMU 11 或更新版本。脚本创建 64 MiB FAT32 ESP，并挂载 QEMU user
networking 的 **e1000** 网卡：

```sh
cargo build --release --target x86_64-unknown-uefi
sh tools/run-qemu.sh
```

环境变量覆盖：

```sh
OVMF_CODE=/path/to/OVMF_CODE_4M.fd \
OVMF_VARS=/path/to/OVMF_VARS_4M.fd \
QEMU_BIN=qemu-system-x86_64 \
sh tools/run-qemu.sh
```

ISO 方式：

```sh
sh tools/mkiso.sh
qemu-system-x86_64 -M q35 -m 512 -smp 2 -vga std \
  -netdev user,id=n0 -device e1000,netdev=n0 \
  -drive if=pflash,format=raw,readonly=on,file=/path/to/OVMF_CODE_4M.fd \
  -drive if=pflash,format=raw,file=/path/to/OVMF_VARS_4M.fd \
  -cdrom build/hywos.iso -boot d
```

终端验证：

```text
net                              # e1000 / MAC / DHCP / 收发包
dhcp                             # 重新执行 DHCP
resolve example.com              # DNS A 记录
ping 10.0.2.2                    # ARP/ICMP
http http://10.0.2.2:8000/       # 自研 TCP HTTP
http https://example.com/        # BearSSL TLS HTTPS
netspeed                         # HTTPS 下载测速
```

## 快捷键

- `F1`：应用启动器
- `F2` / Print Screen：截屏
- `F3`：控制中心
- `F4`：关闭当前窗口
- `F11`：切换最大化
- `Super` / `0`：开始菜单
- `W`：终端

## 边界

- docx/pptx 仅提取正文文本，不保留排版、图片与表格。
- doc/ppt 为二进制兼容文本提取。
- HTTPS 使用 TLS 1.2；暂不支持 TLS 1.3、HTTP/2。
- 证书校验使用内置系统 CA 信任锚；自签名证书默认拒绝。
- UHCI/xHCI 完整驱动与 SMP AP 实际启动尚未实现。
- 分辨率与缩放运行时可切换；窗口状态在切换时会重置。

## 许可

MIT License。开发者：MEMZ-LMXDG。
TLS 组件：BearSSL 0.6（MIT License，见 `kernel/third_party/bearssl/LICENSE.txt`）。
