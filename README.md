# uwctl

机械革命 Z3 Air（准系统 `GM5TGEO`，i7-11800H + RTX 3050）的 EC 控制台，用来替代原厂的「机械革命电竞控制台」。Rust 编写，目标是 Windows 和 Linux 都能用。

原厂控制台的后台服务 `GCUService` 在系统进入新型待机后每 11 秒崩溃一次，而这台机器上的 Windows 又无法关闭新型待机，所以自己写一个。

## 现状

| 功能 | 状态 |
|---|---|
| 读：机型身份、模式、CPU 温度、两个风扇的转速和占空比、电源与电池 | 已在真机验证 |
| 读：显卡温度、功耗、负载（NVIDIA 驱动，不需要管理员权限） | 已验证，与 `nvidia-smi` 一致 |
| 写：`boost on/off`（电源键旁那个 OEM 风扇键的功能） | 已在真机验证，效果与按键一致；不需要激活 |
| 写：`activate`（EC 激活位 `0x741` bit 0） | 已在真机验证：原厂控制台没运行过的开机里这一位是 0，此时功耗墙写了会被 EC 刷回 0；置位后 `mode` 完整生效 |
| 写：`mode gaming/office`（模式字节、CPU 功耗墙、风扇控制位、对应的风扇曲线表） | 已在真机验证，写入的曲线表与原厂的逐字节一致；一次切换约 33 秒；激活位为 0 时会先自动置位 |
| Linux：内核模块 `uwec`（`kernel/`）+ 传输层 `uwec-linux` + 同一套命令行 | 已写完；Linux 目标的编译检查和单元测试通过（在 WSL 里跑的）；**还没在真机上跑过**，模块也还没编译过——下一步是在 Arch 上按下面“Linux”一节的顺序实测。走固件的 ACPI 方法，每次访问约 6 毫秒（Windows 的 WMI 方法是 125 毫秒） |
| 固定风扇转速 `fan <百分比>` | 未做 |
| 托盘程序 `uwctl-tray`（GPUI 面板 + 托盘图标）：左键弹出面板——CPU/GPU 温度与风扇、办公/游戏、风扇加速；右键菜单；启动时套用模式 | 已在真机验证（提权运行）：游戏 → 办公 → 游戏切换全部通过；用真实鼠标键盘事件做的验收 5 步全过；由登录计划任务自动启动 |
| 深色 / 浅色 / 跟随系统主题；办公蓝、游戏橙、风扇加速红 | 深色、浅色已截图确认；跟随系统按 Windows 应用主题切换 |
| 大写锁定、数字锁定、Scroll Lock、Insert 切换时的屏幕提示 | 提示本身已在真机确认；“稳定 350 毫秒才提示”的判定有单元测试，0.2.1 里尚未人工复验 |
| 安装包 `uwctl-setup.exe`（内嵌两个程序，一次 UAC；登录任务；“应用和功能”里可卸载） | 安装 → 卸载 → 安装全流程实测通过 |
| TUI | 不做（已取消：托盘面板就是日常界面，终端里用命令行） |

狂飙模式没有也不做：换主板后的控制台里就没有这个选项，EC 的能力位也显示不支持。

**没有原厂控制台的一次开机是什么样的**（2026-12-01 实测）：EC 自己能正常工作——风扇按它内置的曲线转，不失控；但功耗上限寄存器是 0、RAM 里的风扇曲线表全是 0、激活位是 0。所以在彻底换掉原厂控制台之后，**每次登录要有一次 `uwctl mode gaming --yes`**（或 `office`）把功耗墙和曲线表套上去。安装包装好后，这件事由托盘程序在启动时自动做。

## 安装（用安装包）

运行 release 里的 `uwctl-setup-x.y.z-x86_64.exe`，Windows 会要一次管理员权限（EC 只应答管理员），回车确认即可。它做这些事：

- 把 `uwctl-tray.exe`（托盘面板）和 `uwctl.exe`（命令行）装到 `C:\Program Files\uwctl`；
- 注册计划任务 `uwctl-mode`：登录 30 秒后以管理员身份启动面板，面板启动时套用游戏模式；
- 立刻启动面板，并把托盘图标设成“始终显示”；
- 在“设置 → 应用 → 安装的应用”里登记，从那里卸载即可（卸载会删掉任务、文件和登记项）。

日志和设置在 `C:\ProgramData\uwctl`。命令行选项：`--silent`（不等待按键，看退出码）、`--no-autostart`、`--no-start`、`--dir 路径`、`--uninstall`。

## 构建

```powershell
cargo build --release --workspace --features uwctl/writes --features uwctl-tray/writes   # 命令行 + 托盘程序
cargo build --release --workspace --features uwctl/writes                              # 只编译命令行（带写入）
cargo build --release --workspace                                                      # 只读构建（默认，不含托盘程序）
cargo build --release --manifest-path packaging\uwctl-setup\Cargo.toml                  # 安装包（内嵌上面编出的两个程序）
```

产物是 `target\release\uwctl.exe`（命令行）、`target\release\uwctl-tray.exe`（托盘程序）和 `packaging\uwctl-setup\target\release\uwctl-setup.exe`（安装包）。不带 `--features uwctl/writes` 的构建里命令行根本没有写 EC 的代码；托盘程序要求 `uwctl-tray/writes`，否则不会被构建。托盘程序第一次编译要把 GPUI 整个编一遍，本机约 2–3 分钟；安装包必须在上面的程序编完之后再编，它把那两个 exe 嵌进自己。

Linux 上只编命令行（托盘面板没有 Linux 版）：

```sh
cargo build --release -p uwctl --features uwctl/writes
```

## 使用

凡是访问 EC 的命令都要在**管理员权限**的终端里运行（EC 的 WMI 接口只应答管理员）。只有 `uwctl gpu` 不需要。

```text
uwctl id                      # 这块 EC 是什么：项目号、能力位、当前模式
uwctl status                  # 温度、风扇、模式、电源
uwctl gpu                     # 显卡温度、功耗、负载
uwctl instances --probe       # 列出提供 EC 的 WMI 实例（排错用）
uwctl raw read 0x751          # 读一个或多个寄存器
uwctl raw dump 0x700 0x7FF    # 转储一段寄存器
uwctl boost on                # 演练：只打印将要做什么，不写
uwctl boost on --yes          # 真的写：风扇全速
uwctl boost off --yes         # 恢复
uwctl activate --yes          # 置 EC 激活位（0x741 bit 0）；mode 会自动做，一般不用单独调用
uwctl mode office --yes       # 办公模式：35/35/110 W，办公曲线
uwctl mode gaming --yes       # 游戏模式：80/80/165 W，游戏曲线
```

通用选项：`--timing` 显示 EC 访问耗时；`-o 文件` 把输出同时追加到文件（提权运行时 stdout 抓不到，用它）。

一次 `mode` 要读一百多个寄存器，走 WMI 大约半分钟，进度打在标准错误上。

### 和原厂控制台的关系

原厂控制台在运行时，`boost`、`activate` 和 `mode` 会拒绝写入（加 `--coexist` 才写）。要彻底换成 `uwctl`，先停掉它：

```powershell
Stop-Service GCUBridge -Force
Get-Process GCUService, OSDTpDetect -ErrorAction SilentlyContinue | Stop-Process -Force
Set-Service GCUBridge -StartupType Manual     # 开机不再自动启动服务
```

恢复：`Start-Service GCUBridge; Set-Service GCUBridge -StartupType Automatic`。

服务设为手动后重启，托盘图标（`SystrayComponent.exe`，登录时照常启动）在实测的 25 分钟里**没有**把服务拉起来，`uwctl` 的写入全部正常。托盘程序本身没有服务时做不了什么事，留着不影响。

### 开发时从源码目录安装

不用安装包、直接用 `target\release` 里刚编出来的程序时：

```powershell
pwsh -NoProfile -File scripts\launch-install.ps1              # 启动时套用游戏模式（默认）
pwsh -NoProfile -File scripts\launch-install.ps1 -Mode office  # 改成办公模式
pwsh -NoProfile -File scripts\launch-install.ps1 -Remove       # 卸载任务并退出托盘程序
```

会弹一次 UAC。安装脚本把 `target\release\` 下的 `uwctl-tray.exe` 和 `uwctl.exe` 复制到 `dist\`，注册计划任务 `uwctl-mode`——登录 30 秒后以最高权限启动 `dist\uwctl-tray.exe`（电池供电时也运行，不设运行时长上限）——然后立刻通过任务把它启动一次作为自测，结果写进 `logs\install.log`。**重新编译之后要再跑一次安装脚本**，`dist\` 里的副本才会更新（它也会先退出正在运行的托盘程序）。

## Linux（Arch）

Linux 这一半是两件东西：内核模块 `uwec`（`kernel/`，GPL-2.0+，不到 300 行）把 EC 的寄存器变成 `/dev/uwec` 上的三个 ioctl；传输层 `uwec-linux` 用它。命令行 `uwctl` 在 Linux 上的命令和 Windows 一样（`id / status / gpu / raw / boost / activate / mode`；`instances` 是 Windows 专用的），寄存器表、白名单、掩码、回读校验都是和 Windows 共用的那份 `uwec` 核心，所以安全模型一模一样。

**它比 Windows 那边快得多。** 模块走固件自己的 ACPI 方法——设备 `INOU0000` 上的 `ECRR`（读）和 `ECRW`（写），内核主线的 `uniwill-laptop` 驱动走的也是这条路——每次访问后等 6 毫秒；WMI 方法每次 125 毫秒。本机的 DSDT 里确实有这个设备和这两个方法（2026-12-02 从 Windows 里读出来的）。按 6 毫秒算，`uwctl mode` 的 212 次访问约 1.5 秒，而不是 30 秒。固件里没有这两个方法的机器，模块会退回 WMI 方法。

**还没在真机上跑过。** 模块在 Windows 上编译不了（没有内核头文件），所以它一次都还没编译过；命令行的 Linux 版本只在不接 EC 的情况下跑过测试。

### 安装

```sh
# 1. 内核头文件和 dkms（内核是 linux-lts / linux-zen 的话，换成对应的 *-headers）
sudo pacman -S --needed linux-headers dkms

# 2. 编译并安装模块，设成开机加载
cd kernel && sudo ./install.sh
# 成功的话最后是 /dev/uwec 这一行，和 dmesg 里的
# "uwec: EC access through the ACPI methods of INOU0000 (/dev/uwec, root only); project id 0x10"

# 3. 编译命令行
cd .. && cargo build --release -p uwctl --features uwctl/writes
```

卸载模块：`sudo dkms remove uwec/0.2.1 --all && sudo rm /etc/modules-load.d/uwec.conf`。内核升级后 dkms 会自动重编。手动装一次、不用 dkms 也行：`cd kernel && make && sudo make install && sudo modprobe uwec`。

### 第一次测试，按这个顺序

每一步的输出都留下来（加 `--out 文件名` 可以把输出另存一份）。第 1–3 步只读。

1. `sudo target/release/uwctl id`——`project id` 应是 `0x10 GK7NXXR`，`transport` 一行写明走的是 ACPI 方法。
2. `sudo target/release/uwctl status`——和 `sensors`、`nvidia-smi` 对一下温度。
3. `sudo target/release/uwctl --timing raw dump 0x700 0x7FF --format pairs`——看每次访问多少毫秒（预期 6–10）。
4. `sudo target/release/uwctl mode gaming`（**不带** `--yes`）——只打印计划。确认无误再 `--yes`；风扇会有一两秒的变化，正常。
5. `sudo target/release/uwctl mode office --yes`，再 `mode gaming --yes`——输出里的功耗上限应是 35/35/110 W 和 80/80/165 W，各带一行 `elapsed`。

`modprobe uwec use_wmi=1` 强制走 WMI 方法，可以对比两条路的速度。

### 注意

- `/dev/uwec` 属于 root。模块只是一根管子，哪些寄存器可写由 `uwctl` 的白名单决定，所以别把这个设备改成普通用户可读写。
- 内核主线的 `uniwill-laptop` 驱动机型表里没有这一款，不会自动加载；以后加上了也不冲突——模块只调用 `INOU0000` 的方法，不绑定它。
- Secure Boot 开着的话，自己编的模块要签过名才肯加载。
- 显卡读数走 `libnvidia-ml.so.1`，没装 NVIDIA 驱动时 `gpu` 一栏显示不可用，其余照常。

## 托盘程序 `uwctl-tray`

一个常驻的小程序（GPUI 画的窗口 + 系统托盘图标），要以管理员身份运行——EC 的 WMI 接口只应答管理员，所以由登录计划任务启动，而不是直接双击。

- **托盘图标**是代码画的三叶风扇，颜色随状态变：橙色 = 游戏模式，蓝色 = 办公模式，红色 = 风扇加速中，灰色 = 还没读到 EC；悬停提示里有当前模式和 CPU/GPU 温度。
- **左键**点图标：在图标旁边弹出面板（再点一次收起）。**右键**：菜单——Office / Gaming / Fan boost、Start with Windows（开机自启动开关）、Theme（Dark / Light / Follow system）、Quit。
- 面板：CPU 和 GPU 的温度、风扇转速与占空比，三个按钮，底部一行是功耗上限或最近一次操作的结果；顶上一条细线和按钮用同一种强调色——办公蓝、游戏橙、风扇加速红。点下按钮的那一刻，目标按钮就用强调色描边并显示进度，切换一完成（约 17 秒，程序启动后的第一次约 30 秒；程序校验过确实生效）立刻实心高亮。点别处或按 Esc 收起。
- 主题：深色、浅色或跟随 Windows 的应用主题，选择保存在设置文件里。
- 大写锁定、数字锁定、Scroll Lock、Insert 的状态一变，屏幕下方中间会冒出一个小提示（大写锁定开启时是红色），1.6 秒后消失。只有稳定 350 毫秒以上的变化才算：用 PowerToys 之类把 Esc 和 CapsLock 互换后，每按一次键锁定状态会被切换两次（按下开、抬起关），净效果是没变，也就不提示。
- EC 每 3 秒读一次传感器（11 次访问，约 1.4 秒），功耗上限和激活位只在写入之后重读。
- 启动时先套用 `--mode`（默认游戏）：没有原厂控制台的开机里 EC 不带功耗上限和曲线表，这一步把它们补上（期间面板底部显示进度）。这一次要把曲线表整张读一遍，所以看 EC 当时的状态：已经是目标模式约 18 秒，要从另一个模式切过来约 30 秒，刚开机后表是空的、96 个字节都要写，约 45 秒。
- 一次模式切换：托盘程序启动后的第一次约 30 秒，之后约 17 秒（2026-12-01 实测 17–18 秒）。每次访问 EC 约 128 毫秒是固件定的（实测多个连接并行也不快），能省的只有次数：切换前程序已经逐字节校验过曲线表，之后只写有差异的 44 个字节（每个仍然写入后回读，这一来一回 88 次访问就是那 17 秒的大头），切换前先读 4 个“哨兵”字节确认表还是记忆中的那张，不是就退回完整读取。命令行 `uwctl mode` 是一次性的进程，没有这份记忆，每次都是完整的约 30 秒。
- 退出用菜单里的 Quit：程序会等 EC 线程把手头的写入做完再退出，不会把切换做到一半丢在那里。
- 设置和日志：`C:\ProgramData\uwctl\settings.ini`、`tray.log`（或 `--log` 指定的文件），设置文件里就是 `theme = dark|light|system` 这样一行。
- 测试用的开关：`--show`（启动时把面板钉在屏幕中央）、`--no-apply`（启动时不套用模式）、`--fake`（不需要 EC 和管理员权限的模拟模式）。

已知限制：没有单实例保护，手动再开一个会出现两个图标；界面文字是英文；GPUI 0.2.2 有个上游缺陷——面板最后所在的显示器被拔掉时，隐藏的面板可能自己冒出来（点别处即可收起）。面板不关联输入法（它不输入文字），所以输入法不会截走 Esc。

## 安全模型

- 写入只经过一个模块（`uwec::control`），只能写白名单里的 7 个寄存器和风扇曲线表，每个带位掩码，只改允许的位。激活位 `0x741` 只允许动 bit 0。
- 整份写入计划先对照白名单检查，全部合法才开始写；每个寄存器先读、值不同才写、写后回读，第一个没写进去的寄存器会让后面的全部停止。
- 功耗上限按 PL4 → PL2 → PL1 的顺序写，中间状态不会出现 PL2 高于 PL4 或 PL1 高于 PL2。
- 重写风扇曲线表时先把表从风扇控制上摘下来（此时 EC 用它自带的曲线），写完再挂回去。中途失败，表就保持摘下状态。
- 不是 GM5TG 这一系的板子（项目号 `0x740` 不是 `0x10` 或 `0x20`）一律拒绝写入。
- 不带 `--yes` 只打印计划。
- 这几个寄存器永远不写：`0x759`/`0x75A`（固定占空比，会让 EC 放弃温度保护）、`0x780`/`0x781`（绕过功耗墙）、`0x7C5` 的 bit 4（跳过异常保护）。
- EC 寄存器断电即复位。

## 目录

```text
crates/uwec        核心库：寄存器表、WMI 数据编码、模式与曲线表、写入控制（不含任何 I/O）
crates/uwec-win    Windows 传输层：ACPI-WMI（root\WMI\AcpiTest_MULong.GetSetULong）
crates/uwec-linux  Linux 传输层：/dev/uwec（下面那个内核模块的设备）；ioctl 号在 src/ioctl.rs，与 kernel/uwec_ioctl.h 一致
kernel/            Linux 内核模块 uwec（GPL-2.0+）：经 INOU0000 的 ECRR/ECRW（或 WMI 方法）访问一个寄存器，/dev/uwec 的 ioctl；Makefile、dkms.conf、install.sh
crates/uwctl       命令行；显卡读取（NVML）也在这里，作为库供托盘程序复用
crates/uwctl-tray  托盘程序：EC 线程（worker）、面板视图模型、弹出位置、图标、主题、锁定键状态、自启动任务、设置、日志；GPUI 窗口在 app.rs（仅 Windows）
packaging/uwctl-setup  安装包：把两个程序嵌进一个 exe，装到 Program Files、注册登录任务、登记卸载项（独立的工作区，在上面的程序编完之后再编）
docs/PROTOCOL.md   接口与寄存器表，每条的出处和验证状态
docs/VALIDATION.md 本机的全部实测记录
docs/refs/         查阅过的开源项目源码副本
docs/validation/   每次测试的原始输出
scripts/           提权运行的测试脚本、小工具
```

## 测试

```powershell
cargo test --workspace --features uwctl/writes --features uwctl-tray/writes   # 全部（122 个）
cargo clippy --workspace --all-targets --features uwctl/writes --features uwctl-tray/writes
cargo check --workspace --all-targets --target x86_64-unknown-linux-gnu --features uwctl/writes --features uwctl-tray/writes   # Linux 目标只做类型检查
```

在 Windows 上也能把 Linux 的测试程序真正跑起来（需要 WSL）：用自带的 `rust-lld` 交叉编出静态的 musl 程序，再放进 WSL 执行——

```powershell
rustup target add x86_64-unknown-linux-musl   # 一次
$env:PATH = "$(rustc --print sysroot)\lib\rustlib\x86_64-pc-windows-msvc\bin;$env:PATH"
$env:CARGO_TARGET_X86_64_UNKNOWN_LINUX_MUSL_LINKER = "rust-lld"; $env:RUSTFLAGS = "-C link-self-contained=yes"
cargo test --target x86_64-unknown-linux-musl -p uwec-linux -p uwec -p uwctl --features uwctl/writes --no-run   # 打印出每个程序的路径
```

```sh
# 在 WSL 里
/mnt/e/uwctl/target/x86_64-unknown-linux-musl/debug/build/uwec-linux/<hash>/out/uwec_linux-<hash>
```

`uwec-linux` 里只有在 Linux 上才编译的那几个测试（对着 `/dev/null` 发 ioctl、模块没加载时的提示）就是这样跑过的。内核模块不在这套测试里：它要内核头文件，只能在 Linux 上编。

真机上的测试脚本都要管理员权限，各自带一个 `launch-*.ps1`（弹一次 UAC 并等待）：

| 脚本 | 做什么 |
|---|---|
| `launch-after-reboot.ps1` | 原厂服务停掉并重启之后，EC 自己是什么状态、写入能否保持（VALIDATION §9） |
| `launch-activation.ps1` | 只置激活位看副作用，再切办公、切回游戏，30/90/210 秒后复查 |
| `launch-install.ps1` | 安装：复制到 `dist\`、注册登录任务、启动托盘程序并自测 |
| `launch-tray-test.ps1` | 托盘程序提权运行一轮：面板钉在屏幕中央，自动切办公再切回，到时退出 |
| `launch-tray-click-test.ps1` | 用真实的鼠标键盘事件驱动托盘程序：点图标、点 Office、点 Gaming、失焦收起、Esc 收起。运行期间别碰鼠标 |
| `launch-setup-cycle.ps1` | 安装包全流程：安装 → 检查 → 从安装目录卸载 → 检查 → 再安装 → 检查 |
| `launch-setup.ps1` | 带参数运行安装包（如 `-Arguments "--uninstall","--silent"`） |
| `launch-dump-copy.ps1` | 把 `C:\Windows` 下的蓝屏转储和 WER 报告复制到 `logs\bsod\`，供 `analyze-dumps.sh` 用 WinDbg 自带的 cdb 分析 |

不需要管理员权限的：`fake-drive.ps1` / `fake-shots.ps1`（驱动 `--fake --show` 的模拟面板并截图）、`osd-check.ps1`（触发大写锁定提示并截图）、`probe-point.ps1`（屏幕某点上是哪个窗口）、`key-probe.ps1` + `key-send.ps1`、`mouse-probe.ps1`（按键/鼠标注入能否到达窗口）、`shot.ps1`（截图）、`package-release.ps1`（把 release 文件整理到 `dist\release\`）。

## 许可

用户态代码（`crates/`、`packaging/`）以 **MIT 许可证**发布（见 `LICENSE`）。`kernel/` 下的内核模块是 **GPL-2.0+**（内核接口要求），和用户态分开许可。实现只借鉴了 MIT 许可的项目和 Linux 内核文档/源码里的接口事实，没有复制任何 GPL 项目或无许可证项目的代码。

## 参考来源

| 来源 | 许可证 | 用途 |
|---|---|---|
| Linux 内核文档 `Documentation/wmi/devices/uniwill-laptop.rst`，及主线驱动 `drivers/platform/x86/uniwill/uniwill-acpi.c` | GPL-2.0+ | 接口事实：`GetSetULong` 的格式、`INOU0000` 的 `ECRR`/`ECRW`、`0x741` bit 0 的含义 |
| [open-uniwill-cc](https://github.com/aspidovss/open-uniwill-cc) | MIT | 接口事实、寄存器说明 |
| [tuxedo-drivers](https://github.com/tuxedocomputers/tuxedo-drivers) | GPL-2.0+ | 仅作行为参考 |
| [MechControl-RE](https://github.com/Liddo-kun/MechControl-RE) | 无 | 仅作行为参考 |
| [GPUI](https://github.com/zed-industries/zed/tree/main/crates/gpui)（`gpui` 0.2.2） | Apache-2.0 / GPL-3.0，按 Apache-2.0 使用 | 托盘程序的窗口框架（依赖） |
| [tray-icon](https://github.com/tauri-apps/tray-icon) 0.27 | Apache-2.0 / MIT | 托盘图标与菜单（依赖） |

寄存器表里每个数字的来源和验证情况见 `docs/PROTOCOL.md`。
