# Hextech Protocol（海克斯协议）— VERA20k Mod

为 [VERA20k](https://github.com/YuriPlanet/vera20k)（红色警戒2：尤里的复仇跨平台 Rust 引擎）制作的海克斯强化三选一模式 Mod。

## 特色玩法

- **三轮海克斯强化（最多 4 槽）**：白银 / 黄金 / 棱彩三档品质，共 **38 张**强化卡（11 白银 / 12 黄金 / 15 棱彩，含盟军「光棱矩阵」、苏军「钢铁洪流」、尤里「心灵超频」阵营专属棱彩，以及可解锁第 4 枚额外黄金槽的「再接再厉」）。
- **对标 LoL 海克斯大乱斗 UI**：整卡点击交互与 4 态悬浮流光、每张卡下方独立海克斯骰子单卡刷新（默认每卡每轮 1 次，「掷骰狂人」每卡额外 +2 次）、12 套专属矢量徽章、右上角 4 槽六边形海克斯符文 HUD 与全员海克斯情报面板。
- **AI 自动选卡 & 联机锁步兼容**：逻辑完全运行在确定性 `rules.wasm` 中，支持存档与多人联机校验。
- **快捷键**：`F6` 展开/收起面板，`Alt+1/2/3` 选择对应卡片，`Shift+1/2/3` 单独刷新第 1/2/3 张卡，`Shift+F8` 单人遭遇战测试选卡器（联机自动禁用）。

> 完整机制规则与 **38 张海克斯强化详细图鉴** 请参阅：[玩法详细策划文档（GAMEPLAY.md）](GAMEPLAY.md)。

## 直接安装游玩

1. 将本仓库中的 [`mod/`](mod/) 目录复制并重命名为 `Hextech`，放入 VERA20k 的 `Mods/` 目录（例如 `VERA20k/Mods/Hextech/`）。
2. 启动 VERA20k，在 Mod 列表中选择 **Hextech Protocol (海克斯协议)** 即可游玩。

## 目录结构

```text
.
├── data/        # 共享强化定义、协议常量与 no_std 文本辅助
├── rules/       # rules.wasm：锁步模拟逻辑、规则补丁与强化效果
├── ui/          # ui.wasm：客户端选卡界面、HUD 与热键
├── mod/         # 可直接游玩的打包产物（mod.ini、贴图、rules.wasm、ui.wasm）
├── gen_art.py   # UI 贴图生成脚本（Pillow 2x 超采样）
└── build.sh     # 编译 rules.wasm / ui.wasm 并同步到 mod/ 与本地 Mods/Hextech/
```

## 从源码构建

需要 Rust（带 `wasm32-unknown-unknown` target）以及同级的 `../wasm-sdk/rust/vera20k-sdk`：

```zsh
rustup target add wasm32-unknown-unknown
./build.sh
```

如需重新生成 UI 贴图（依赖 Python 3 + Pillow）：

```zsh
python3 gen_art.py
```
