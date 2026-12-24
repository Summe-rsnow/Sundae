<div align="center">

<img src="assets/logo.svg" alt="Sundae Logo" width="104" />

# Sundae

**专为 Windows Scoop 打造的轻快原生桌面软件包管理器**

基于 **Rust + [NSH](https://github.com/longbridge/nsh) `0.11.0` + [Bento](https://github.com/Summe-rsnow/Bento) `v2.2.0`** 构建，纯原生渲染，无 JavaScript 运行时开销。

<p>
  <a href="https://github.com/Summe-rsnow/Sundae/releases"><img src="https://img.shields.io/github/v/release/Summe-rsnow/Sundae?style=flat-square&label=Release&color=f43f5e" alt="Latest Release" /></a>
  <img src="https://img.shields.io/badge/Rust-2024-orange?style=flat-square&logo=rust" alt="Rust 2024" />
  <img src="https://img.shields.io/badge/NSH-0.11.0-6366f1?style=flat-square" alt="NSH 0.11.0" />
  <img src="https://img.shields.io/badge/Platform-Windows%2010%2B-0ea5e9?style=flat-square" alt="Platform Windows 10+" />
  <a href="LICENSE"><img src="https://img.shields.io/badge/License-Apache--2.0-146c2e?style=flat-square" alt="License Apache-2.0" /></a>
</p>

<p>
  <a href="https://github.com/Summe-rsnow/Sundae/releases">下载 Release</a> ·
  <a href="https://github.com/Summe-rsnow/Bento#-家族工具集">Bento 家族工具集</a>
</p>

</div>

---

## ✨ 核心特性

- **探索软件 (Discover)**：并行扫描本地 Bucket 清单，虚拟化贴边列表流畅检索软件，支持渐隐横向 Bucket 筛选、Manifest 详情查看与一键安装。
- **已安装与更新 (Installed & Updates)**：实时过滤已安装应用（支持「全部 / 可更新」筛选）、自动比对版本差值并置顶展示 `v旧 → v新` 徽章，支持单个更新、同步仓库源、一键全部更新、版本锁定（Hold / Unhold）、快速打开安装目录或 `manifest.json`、带 `--purge` 选项的确认卸载。
- **仓库源管理 (Buckets)**：一键添加常用官方/热门 Bucket 或自定义 Git 仓库源，移除前提供安全确认。
- **选项配置 (Config)**：可视化管理 `~/.config/scoop/config.json`（代理、GitHub Token、Aria2 加速、镜像源等，保留未知字段），支持静默开机自启与托盘关闭策略。
- **实时终端抽屉与桌面体验**：内置可折叠流式任务终端（支持队列与中断）、可视化快捷键录制/解绑（默认 `Ctrl+R` 刷新 / `Ctrl+J` 终端）、鼠标侧键返回、浅/深/跟随系统主题、窗口记忆与自动更新检测。

---

## 🚀 快速开始

### 下载安装

依赖本地已安装的 [Scoop](https://scoop.sh/)。前往 [GitHub Releases](https://github.com/Summe-rsnow/Sundae/releases) 下载 Windows 安装包（`.exe`）或便携包（`.zip`）。

### 从源码运行

需要 [Rust](https://www.rust-lang.org/tools/install)（Edition 2024）与 [NSH CLI](https://nsh.dev/docs/installation)：

```bash
nsh run                        # 运行开发版
nsh check && nsh test          # 检查与测试
nsh package --target windows   # 打包 Windows 发行版
```

---

## 📄 开源协议

[Apache License 2.0](LICENSE) · 属于 [Bento 家族工具集](https://github.com/Summe-rsnow/Bento#-家族工具集)
