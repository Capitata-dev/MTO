# Music Take-Out (MTO)

PC の音楽ライブラリを、どんな機器にも持ち出せるようにするユーティリティです。
USB ストレージとして見える DAP や SD カードにも、MTP でつながる Android スマホにも送れます。

- 中心部分: Rust
- 画面: Tauri（HTML / CSS / TypeScript）を予定
- オフラインで動きます。オンライン機能は設定でオンにしたときだけ使います。

## 今の状態

試作の段階です。まずは「この PC から機器が見えるか」を確かめています。

| crate | 内容 |
|---|---|
| `crates/mto-device` | 機器の検出（ドライブ文字の機器 / WPD・MTP の機器） |

## 試し方（Windows）

```powershell
cargo run -p mto-device --bin mto-probe
```

ドライブの一覧と、WPD（MTP）で見える機器の一覧が出ます。MTP の機器は保存領域と容量も出ます。

MTP の書き込み試験（`Music/MTO-test/` に 8 MB のファイルを書いて読み戻し、最後にフォルダごと消す）:

```powershell
cargo run -p mto-device --bin mto-probe -- push-test "Pixel 7a"
```

試験が途中で止まって `Music/MTO-test/` が残ったときは、次で消せます。

```powershell
cargo run -p mto-device --bin mto-probe -- cleanup-test "Pixel 7a"
```

USB ストレージの機器（ドライブ文字が付くもの）の書き込み試験。`<ドライブ>\MTO-test\` を使い、最後に消します。取り外せるドライブにだけ書きます。

```powershell
cargo run -p mto-device --bin mto-probe -- drive-test F:
```

### 確認できたこと

| 日付 | 機器 | 結果 |
|---|---|---|
| 2026-11-24 | Pixel 7a（MTP） | 一覧・保存領域・書き込み・読み戻し・削除 OK。書き込み 約30 MB/s、読み込み 約38 MB/s |
| 2026-11-24 | DAP（USB ストレージ、exFAT 256GB、「Linux File-CD Gadget」） | 書き込み・読み戻し・削除 OK。書き込み 約10 MB/s（中の SD カードが遅いため） |

## ライセンス

[FSL-1.1-ALv2](LICENSE.md)（Functional Source License 1.1、Apache 2.0 への移行付き）。
ソースは公開しますが、競合する商用利用はできません。各リリースは公開から2年後に Apache License 2.0 で使えるようになります。
文面は [fsl.software](https://fsl.software/) の公式テンプレートのままで、著作権表示の行だけを埋めています。
