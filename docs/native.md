# StackPier Native 试用版

本版沿用 StackPier 0.6.1 的 Rust 后端。窗口使用 eframe，egui 通过 OpenGL 绘制控件和图表。终端使用 vt100 解析控制序列。渲染过程不加载 HTML、JavaScript、WebKit 或 WebView2。文件选择器和凭据存储调用系统接口，主界面采用 Rust 自绘控件。

## 试用

[原生版 macOS 安装包](https://github.com/Wystan68/StackPier/releases/download/v0.6.1/StackPier-Native-macOS-arm64.pkg) · [原生版 Windows x64 安装程序](https://github.com/Wystan68/StackPier/releases/download/v0.6.1/StackPier-Native-Windows-x64-Setup.exe)

- macOS Apple Silicon 双击 .pkg 安装后打开 `StackPier Native.app`。该包为本地临时签名，未经公证。
- Windows x64 运行 `StackPier-Native-Windows-x64-Setup.exe`。未做发行签名，显卡驱动需支持 OpenGL。部分远程桌面或虚拟机可能无法创建图形上下文。
- 和原版共享服务器、指纹、凭据、设置及 AI 历史。已有密码可能需要重新授权访问。为了避免两个进程覆盖同一份本地配置，请先退出另一版本再修改设置。
- 点击左侧加号新建连接，在服务器旁的菜单中管理密码。SSH 会话中可拖动栏间分隔线，点击上方 AI 或文件按钮收起相应面板。点击终端获得键盘焦点，拖选后可复制或引用到对话草稿。
- 点击运行状态或侧栏曲线打开监控详情。下方运维助手可以切换主机范围。在左下角的界面与模型设置中编辑操作规范，保存后用于后续对话。
- 点击运维助手右上方的「展开」可在主工作区阅读长回复，点击「恢复分栏」回到终端。Markdown 表格按列对齐，过宽时可横向滚动。「复制回复」保留原始 Markdown，「复制代码」只复制代码块。
- 试用版支持常用 ANSI 颜色、方向键、组合键、中文输入、滚动和选择。复杂终端鼠标协议、部分全屏程序及富文本表格排版与 WebView 版可能有差异。Markdown 仅渲染文字，不加载外部图片或打开外部链接。

## 构建

默认构建仍生成 WebView 版。独立构建原生版时必须关闭默认功能，避免引入浏览器组件。

```sh
cargo run --release --locked --no-default-features --features native
cargo test --release --locked --no-default-features --features native
```

在 macOS 运行 `./build-native.sh` 生成独立应用包和 PKG。若需交叉编译 Windows x64，先安装 Rust 目标 `x86_64-pc-windows-gnu`，将 LLVM_MINGW 指向 LLVM-MinGW 工具链目录，运行 `./build-native.sh --windows`。在项目根目录执行 `makensis /DNATIVE /DVERSION=0.6.1 packaging\StackPier.nsi` 生成 Windows 安装程序（需要 NSIS 3，在 Windows 上运行）。也可在 Windows 使用 MSVC 工具链执行上述 Cargo 命令。
