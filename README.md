# 栈桥-StackPier

用 Rust 开发的 SSH 桌面客户端。在同一窗口里操作终端、传输文件、查看服务器状态，也能直接向 AI 运维助手提问。

[原生版 macOS 安装包](https://github.com/Wystan68/StackPier/releases/download/v0.6.1/StackPier-Native-macOS-arm64.pkg) · [原生版 Windows x64 安装程序](https://github.com/Wystan68/StackPier/releases/download/v0.6.1/StackPier-Native-Windows-x64-Setup.exe) · [构建说明](docs/native.md)

**WebView 版**　[Windows x64 安装版](https://github.com/Wystan68/StackPier/releases/latest/download/StackPier-Windows-x64-Setup.exe) · [Windows x64 单文件版](https://github.com/Wystan68/StackPier/releases/latest/download/StackPier-Windows-x64.exe) · [macOS 安装包（Apple Silicon）](https://github.com/Wystan68/StackPier/releases/latest/download/StackPier-macOS-arm64.pkg) · [版本说明](https://github.com/Wystan68/StackPier/releases/latest)

![栈桥工作界面，左侧显示服务器与监控曲线，中间是终端和 AI 对话，右侧是 SFTP 文件列表。图中使用模拟数据。](docs/stackpier.png)

## 主要功能

- **SSH 连接**　用多个标签页管理服务器，支持密码和私钥登录，可通过系统凭据管理器记住密码。
- **文件传输**　通过 SFTP 或 FTP 浏览远程目录、上传和下载文件。
- **Linux 监控**　查看各 CPU 核心和内存的使用趋势、磁盘挂载、网络上下行速率及 Docker 容器。默认显示前 30 个进程，可搜索全部进程。
- **AI 运维助手**　每台服务器独立保留上下文，可选择多台主机一起分析。支持 Markdown、自定义模型和操作规范，执行只读检查前需确认。
- **界面设置**　可切换中文或英文，分别调整界面和终端字号。

[纯 Rust 原生界面试用版 · 说明与构建](docs/native.md)
