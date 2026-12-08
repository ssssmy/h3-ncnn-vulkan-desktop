# H3 Studio

面向初学者的 [`nihui/h3-ncnn-vulkan`](https://github.com/nihui/h3-ncnn-vulkan) Windows 桌面客户端。

H3 Studio **不重新实现** MiniMax-H3。它只做四件事：下载官方 Windows 引擎、下载对应的模型包、用表单填写生成参数、看日志并打开成片。

界面是中文。技术栈是 **Tauri 2 + React + TypeScript**，版本 0.1.0。

## 许可边界

| 部分 | 许可 | 是否随本仓库发布 |
| --- | --- | --- |
| H3 Studio 源码 | Apache-2.0 | 是 |
| `h3-ncnn-vulkan` 引擎 | Apache-2.0 | 否，运行时从 GitHub Releases 下载 |
| MiniMax-H3 转换权重 | MiniMax H3 Community License | 否，由用户单独下载 |

详见 [`LICENSE`](LICENSE) 和 [`NOTICE`](NOTICE)。

## 使用前准备

- Windows 10/11 x64
- 支持 Vulkan 的显卡和驱动
- 足够大的磁盘：文生视频约 **128 GB**，完整包约 **206 GB**
- 模型下载需要 Hugging Face CLI：

```bash
pip install -U "huggingface_hub[cli]"
```

国内网络可以把准备页的 Hugging Face Endpoint 改成 `https://hf-mirror.com`，然后点保存。

开发本仓库还需要 [Node.js](https://nodejs.org/) 20+、[Rust](https://rustup.rs/) stable（本仓库 `rust-version` 为 1.77）和 MSVC Build Tools。

## 第一次使用

1. 在大磁盘上选择工作目录。已有引擎或模型时，不必重下，把下面的目录指到现有文件夹即可。
2. 点 **下载引擎**。当前下载的发行包是 `h3-ncnn-vulkan-20261205-windows.zip`。
3. 在模型包里点 **文生视频（推荐起步）**。这一步通过本机的 `hf` 命令下载。
4. 打开 **开始生成**。先用 384×256 预览、默认显存预算 4096 试一次。

目录含义：

| 目录 | 填哪一层 |
| --- | --- |
| 引擎目录 | 解压根目录，里面能看到 `h3-ncnn-vulkan.exe`。例如 `C:\AI\h3-ncnn-vulkan` |
| 模型目录 | 包含 `h3/` 的那一层，不要再点进 `h3` |
| 输出目录 | 成片写入这里，文件名用 `.webm`（有损）或 `.mkv`（无损） |
| LoRA 目录 | 适配器下载到这里，并保持上游文件名 |
| 权重临时目录 | 显存放不下时，权重临时写到这里，选剩余空间大的磁盘 |
| 显卡序号 | `-1` 自动选择。`0` 是日志里的第一块显卡 |

## 生成

三种模式对应引擎的 `-t`：

| 模式 | 最少要有什么 |
| --- | --- |
| 文生视频 | 提示词 |
| 首尾帧 | 一张关键帧、最后一帧，或一条参考音频 |
| 参考生成 | 一张图、一段视频，或一条音频 |

宽和高按 32 对齐，范围 32–4096。帧数大于 5 且不超过 345；引擎按 `17×n+5` 对齐，6–21 会抬到 22。步数是 `-l`，范围 2–1000。4-step 适配器填 5，不是 4。

首尾帧里，两张及以下只用一条提示词和一条帧数。三张及以上才按相邻关键帧分段，最后一帧也算一张。参考生成最多 9 张图、3 段视频、3 条音频。提示词里的占位是 `<Audio 1>`、`<Video 1>`。

显存预算默认 **4096 MiB**。8 GB 显卡上若自动预算顶满，文本编码器会放不下；还失败就改成 2048。填 0 表示交给引擎自动决定。内存预算填 0 也是自动。

**高级选项**里的粗糙模式、K/V 缓存和预计算调制表不是日常必填。点 **只预计算** 时不输出视频，也不带图片、音频和最后一帧，粗糙模式按 0 计算。

## LoRA

下载在 **准备环境** 的 LoRA 卡片里。生成页只选择已经下好的文件和强度。

选中能识别的文件后，步数会填成引擎预设：

| 适配器 | 步数 | 说明 |
| --- | --- | --- |
| pi-H3 4-step / 2-step | 5 / 3 | 只能用于文生视频或首尾帧，强度固定为 1，不能叠两个。下载时会补上 `h3/transformer/pi-h3.safetensors` |
| Pika Flex 4-step | 5 | 保留官方文件名，引擎才能认出预设 |
| Larry Turbo V4 / 4-step | 7 / 5 | 文生视频或首尾帧 |
| 360 Orbit | 29 | 首尾帧。两张关键帧用同一张图 |
| Character Swap V1.5、Fight Flow V2 | 保持 50 | 参考生成。换角色时，源视频用参考视频，新角色用关键帧 |

空的 LoRA 行不会传给引擎。目录里显示已下载，也不等于这次生成会用它。

## 开发

```bash
npm install
npm run tauri:dev
```

生产包：

```bash
npm run tauri:build
```

检查：

```bash
npm run typecheck
cargo fmt --all -- --check
cargo clippy --all-targets -- -D warnings
cargo test --lib
```

`cargo` 不在 PATH 上时，使用 `%USERPROFILE%\.cargo\bin\cargo.exe`。

```text
src/                 React 界面
src-tauri/           Rust / Tauri
  src/engine.rs      下载并定位引擎
  src/models.rs      模型包检查和 hf 下载
  src/loras.rs       LoRA 目录扫描、下载和建议步数
  src/runner.rs      组装命令、校验参数、看管生成进程
  src/settings.rs    本机设置
.github/workflows    CI：类型检查、fmt、clippy、测试
```

参数是否传给引擎，以 `runner.rs` 的 `build_args` 和 `validate_request` 为准。引擎自身的开关见上游 `src/main.cpp`。

## 参与贡献

请先读 [`CONTRIBUTING.md`](CONTRIBUTING.md)、[`SECURITY.md`](SECURITY.md) 和 [`CODE_OF_CONDUCT.md`](CODE_OF_CONDUCT.md)。

## 致谢

- [nihui/h3-ncnn-vulkan](https://github.com/nihui/h3-ncnn-vulkan)
- [ncnn](https://github.com/Tencent/ncnn)
- [Tauri](https://tauri.app/)
