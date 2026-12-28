<p align="center"><img src="assets/grove.png" alt="Grove" width="80" height="80"></p>

# Grove

*所有工作树，尽在一处。*

[English](README.md) · 简体中文 · [工作树标签](docs/labels.md#中文说明) · [开发指南](CONTRIBUTING.md)

Grove 是一款管理 Git 工作树的原生桌面工具。选中任务，就能看到哪些仓库有改动，并用对应的编辑器打开工作树。应用使用 Rust、GPUI、GPUI Kit 和 SQLite 构建，支持简体中文和英文。打开 **设置 → 通用 → 界面语言 / Language** 即可预览切换。保存后重启仍然生效，取消则恢复原语言。

## 下载安装

[下载 Grove](https://github.com/zhongyueming1121/grove/releases/latest) · Apple 芯片的 Mac 选 **macOS arm64**，Intel Mac 选 **macOS x64**，搭载 64 位 Intel 或 AMD 处理器的 Windows 电脑选 **Windows x64**。

## 一个任务涉及三个仓库时

例如，订单导出需要同时修改 Java 接口、Web 界面和 Go 异步任务。给三棵工作树填写相同的 `taskId`，再分别说明各自的职责。展开「订单导出」就能看见三棵树的改动情况。选中接口可用 IntelliJ IDEA 打开，选中异步任务可用 GoLand 打开。Maven 多模块工程会从项目根目录打开。

- **查找工作树**　按任务名、分支、迭代或模块搜索。可切换任务与工作树视图，按最近提交时间或目录创建时间筛选。
- **继续开发**　收藏任务，重新打开项目，或返回关联的 AI 会话。自动匹配有误时可手动修正。
- **核对改动**　分别查看未提交改动和本地提交。清理前可先检查 Git 交付状态。
- **调整偏好**　按语言或项目指定编辑器，管理快捷键，安装[自定义主题](themes)。

## 编译与启动

请安装当前稳定版 Rust 和 Git。首次编译会下载 `Cargo.lock` 中锁定的依赖。

| 平台 | 其他工具 |
| --- | --- |
| macOS，Apple 芯片或 Intel | Xcode 命令行工具、Python 3 |
| Windows x64 | Rust MSVC x64、Visual Studio 2022 C++ 构建工具、含 `rc.exe` 和 `fxc.exe` 的 Windows SDK、CMake、PowerShell 7 |

```sh
git clone https://github.com/zhongyueming1121/grove.git
cd grove
cargo run --locked
```

1. 在「设置」中添加存放 Git 仓库的工作区。
2. 核对扫描范围。智能扫描可找到 Git 登记在目录外的关联工作树。其他位置的独立克隆可添加到「额外扫描目录」。
3. 在「我的任务」中双击任务展开列表，选中工作树后按回车打开项目。还没有标签时，可从「工作树」视图开始。
4. 如需跨仓库分组，可添加[本地标签](docs/labels.md#中文说明)。任务分组无需连接服务端。

## 数据与安全

索引和偏好保存在本机。启动时可先显示缓存结果，再由后台扫描更新。会话发现会读取本地工具数据，可在设置中检查已启用的来源。打开外部应用或执行远程 Git 检查时，可能会访问你配置的服务。

移除扫描目录会保留磁盘上的文件。清理工作树是独立操作，可能删除文件。确认前请核对所选路径和 Git 状态。安全问题请参阅[安全说明](SECURITY.md)。

## 开发和测试

```sh
cargo fmt --all --check
cargo clippy --locked --all-targets --features driver -- -D warnings
cargo test --locked --features driver
```

[开发指南](CONTRIBUTING.md)列出了隔离测试数据、平台打包步骤和测试前提。当前版本的范围见[更新记录](CHANGELOG.md)。

## 授权

Grove 源码公开可查阅，版权所有者保留所有权利。本仓库未授予开源许可或商业使用许可。详见 [LICENSE](LICENSE)。
