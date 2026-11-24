# Music Take-Out (MTO)

PC の音楽ライブラリを、どんな機器にも持ち出せるようにするユーティリティです。
USB ストレージとして見える DAP や SD カードにも、MTP でつながる Android スマホにも送れます。

- 中心部分: Rust
- 画面: Tauri（HTML / CSS / TypeScript）を予定
- オフラインで動きます。オンライン機能は設定でオンにしたときだけ使います。

## 今の状態

試作の段階です。コマンドラインから「足りない曲だけ送る」同期ができます（形式の変換はまだしません）。

| crate | 内容 |
|---|---|
| `crates/mto-core` | OS に依存しない中心部分。曲の並べ方、ライブラリの読み込み、機器の目印、同期の計画と実行 |
| `crates/mto-device` | Windows の機器操作。ドライブ文字の機器（USB ストレージ）と WPD / MTP の機器 |
| `crates/mto-cli` | `mto` コマンド（試作） |

方針は `docs/` にまとめています。

- [docs/device-registration.md](docs/device-registration.md): 機器の見分け方と登録
- [docs/device-layout.md](docs/device-layout.md): 機器の中での曲の並べ方

## 使い方（Windows・試作）

```powershell
cargo build -p mto-cli
```

つながっている送り先の一覧:

```powershell
.\target\debug\mto.exe devices
```

同期（`--dry-run` を付けると、計画だけ出して機器には何も書きません）:

```powershell
.\target\debug\mto.exe sync D:\Music F: --music-dir Music --dry-run
```

```powershell
.\target\debug\mto.exe sync D:\Music "mtp:Pixel 7a" --music-dir Music
```

- 送り先は `F:` のようなドライブか、`mtp:` に続けて MTP 機器の名前（一部でよい）。
- 取り外せるドライブにだけ送ります。内蔵ドライブには送りません。
- MTO が入れた曲は、機器の `.mto/manifest.json` に記録します。**記録にないファイル（手で入れた曲など）は上書きも削除もしません。**
- ライブラリから消えた曲も、今は機器から消しません（数を表示するだけ）。

### 試験用のコマンド

```powershell
.\target\debug\mto.exe dev-make-library <フォルダ>
```

タグ付きの短い無音 WAV（2枚組、普通のアルバム、タグのない曲、使えない文字を含む曲）を作ります。

```powershell
.\target\debug\mto.exe dev-cleanup F: MTO-test
```

試験で作った音楽フォルダと `.mto` を機器から消します。

`mto-probe`（機器の一覧と、MTP / ドライブの書き込み試験）も残しています。

```powershell
cargo run -p mto-device --bin mto-probe
```

```powershell
cargo run -p mto-device --bin mto-probe -- push-test "Pixel 7a"
```

```powershell
cargo run -p mto-device --bin mto-probe -- drive-test F:
```

### 確認できたこと

| 日付 | 機器 | 結果 |
|---|---|---|
| 2026-11-24 | Pixel 7a（MTP） | 一覧・保存領域・書き込み・読み戻し・削除 OK。書き込み 約30 MB/s、読み込み 約38 MB/s |
| 2026-11-24 | DAP（USB ストレージ、exFAT 256GB、「Linux File-CD Gadget」） | 書き込み・読み戻し・削除 OK。書き込み 約10 MB/s（中の SD カードが遅いため） |
| 2026-11-24 | DAP（同上） | `mto sync` で試験用ライブラリ 5 曲を並べ方どおりに送り、2回目は 0 曲（全部「入っている」）。`--dry-run` は何も書かない |
| 2026-11-24 | Pixel 7a（MTP） | `mto sync` で同じ 5 曲を `Music/MTO-test` に送り、2回目は 0 曲。試験のあと `Music/MTO-test` と `.mto` を消した |

## ライセンス

[FSL-1.1-ALv2](LICENSE.md)（Functional Source License 1.1、Apache 2.0 への移行付き）。
ソースは公開しますが、競合する商用利用はできません。各リリースは公開から2年後に Apache License 2.0 で使えるようになります。
文面は [fsl.software](https://fsl.software/) の公式テンプレートのままで、著作権表示の行だけを埋めています。
