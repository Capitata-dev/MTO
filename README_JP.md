<h1 align="center">Music Take-Out</h1>

<p align="center">
  PC の音楽ライブラリを、どのプレーヤーにも持ち出せます。<br>
  Android スマホや音楽プレーヤーをつなぐと、足りない曲だけが USB で、<br>
  その機器が鳴らせる形式で送られます。サーバーもクラウドもアカウントも使いません。
</p>

<p align="center">
  <a href="README.md">English</a> ·
  <a href="#ビルド">ビルド</a> ·
  <a href="#今の状態">今の状態</a> ·
  <a href="https://capitata.dev">capitata.dev</a>
</p>

Music Take-Out（MTO）は、PC の曲を、つないだプレーヤーにコピーするユーティリティです。MTP でつながる Android スマホにも、ドライブとして見える音楽プレーヤー（DAP）、SD カード、USB メモリにも送れます。足りない曲だけを送り、アーティストとアルバムごとに並べ、鳴らせない形式は変換します。PC のライブラリは書き換えません。処理はすべて PC の中で行われます。

## できること

- **どのプレーヤーにも。** MTP（ほとんどの Android スマホ）と USB ストレージ（ほとんどの DAP、SD カード）を同じように扱います。機器は、ドライブ文字ではなく、機器の中に置く小さな目印のファイルで見分けます。
- **足りない曲だけ。** 2回目の同期では何も送りません。PC の曲が変わったときは送り直します。
- **整ったフォルダ。** `アルバムアーティスト/アルバム/01 曲名.flac`。複数枚組は `1-01 曲名.flac`、タグのない曲は `Unknown Artist/Unknown Album` に入ります。[並べ方](docs/device-layout.md)、[複数の経路でつながる機器](docs/device-connections.md)を参照してください。
- **タグを正しく。** 古い文字コード（Shift_JIS など）で書かれたタグや、一部のソフトだけが使う項目（Music Center の WAV のタグなど）も正しく読み、機器に送るコピーには標準の UTF-8 のタグを書きます。
- **鳴らせる形式で。** 機器ごとに、鳴らせる形式とプリセット（そのまま、FLAC、MP3 320kbps、Opus）を持ちます。Android には ALAC を FLAC にし、DSD を鳴らせない機器には DSD を FLAC 24bit / 176.4kHz にし、32bit は 24bit にします。非可逆の曲は、機器が鳴らせるなら別の非可逆形式に変換しません。変換したファイルは PC にキャッシュします。
- **ファイルを大切に。** MTO が上書きや削除をするのは、MTO 自身が入れたと機器の `.mto/manifest.json` に記録したファイルだけです。手で入れた曲には触れません。ライブラリから消えた曲も、機器からは消しません。

## 今の状態

プレビュー版（0.1）です。画面では、ライブラリの再生（WASAPI の共有・排他、アップサンプリングも選べる）、プレイリストと自動で更新されるプレイリスト、CD の取り込み、つないだ機器への同期ができます。つないでいない機器の分は、つながるまで同期待ちとして取っておきます。Windows 11 で動きます。中心部分は Windows に依存しないので、Linux と macOS にも広げられます。無線と AOA 経路のスマホ側アプリは、まだデザインが決まっていません。

| 試した機器 | 結果 |
| --- | --- |
| Pixel 7a（MTP） | 検出、書き込み、読み戻し、削除、同期と再同期。書き込みは約 30 MB/s |
| USB ストレージの DAP（exFAT、256GB） | 同上に加えて、FFmpeg 9.0（LGPL 版）での変換。ALAC → FLAC（カバーも引き継ぎ）、32bit 352.8kHz → 24bit 176.4kHz、Opus への切り替えと戻し |

## インストール

[Releases](https://github.com/Capitata-dev/MTO/releases) から `Music Take-Out_0.1.0_x64-setup.exe` をダウンロードして実行します。今の Windows のユーザーだけに入り、管理者の権限は要りません。変換に使う FFmpeg（LGPL 版）も一緒に入ります。インストーラーにはまだ署名がないため、初回は Windows SmartScreen に止められることがあります。そのときは「詳細情報」→「実行」を選んでください。アンインストールは「設定」→「アプリ」からできます。

## コマンドラインのツール

```powershell
.\target\debug\mto.exe devices
```

```powershell
.\target\debug\mto.exe sync D:\Music "mtp:Pixel 7a" --music-dir Music --dry-run
```

- 送り先は、ドライブ（`F:`）か、`mtp:` に続けて機器の名前の一部、または `phonelink:` に続けてスマホの名前の一部（Windows のモバイル連携で見えるスマホ。無線）です。
- スマホは、最初の1回は USB で同期します。そのあと `mto link "mtp:Pixel 7a" "phonelink:Pixel 7a"` で、モバイル連携のフォルダが同じスマホだと教えると、次からは無線でも同期できます。無線で差し替えたファイルは、スマホのごみ箱へ移します。[1 台の機器に、いくつもの経路でつながるとき](docs/device-connections.md)を参照してください。
- `--dry-run` を付けると、計画を表示するだけで、機器には何も書きません。
- `--device android|dap|dap-dsd|mp3` で機器が鳴らせる形式を（MTP の機器は `android`、ドライブは `dap` が既定）、`--preset original|flac|mp3|opus` で変換の方針を選びます。
- `--info-encoding utf-8|source|shift-jis|none` で、タグを書き直す WAV の RIFF INFO をどの文字コードで書くかを選びます（既定は UTF-8）。Windows のエクスプローラーは INFO をパソコンの文字コードで読むので、日本語の Windows では `shift-jis` か `source` にするとエクスプローラーでも日本語が正しく見えます。プレーヤーが読む ID3 タグは、どれを選んでも UTF-8 です。
- 変換には **LGPL 版の FFmpeg** を使います。MTO に同梱し、プログラムの隣の `ffmpeg\` に置きます。取ってくるのは `scripts\fetch-ffmpeg.ps1` です（「ビルド」を参照）。別の FFmpeg を使うときは、`--ffmpeg` か環境変数 `MTO_FFMPEG` で場所を指定します。
- 書き込むのは取り外せるドライブだけで、内蔵ドライブには書きません。

## プライバシー

MTO にはアカウントもテレメトリーもありません。ネットワークを使うのは、CD を取り込むときに曲名とジャケットを調べるときだけで、送るのは CD の Disc ID です。あなたについての情報は送りません。保存するのは、PC の変換キャッシュと、機器ごとの小さなファイル2つ（PC にもその控え）だけです。[プライバシーについて](PRIVACY.md)を参照してください。

## ビルド

Windows 11、Rust（stable、MSVC ツールチェーン）、C++ のワークロードと CMake ツール（libFLAC 用）を入れた Visual Studio Build Tools、画面のページ用の Node.js が必要です。`crates/mto-device` は、私たちの別のライブラリ 2 つを `third_party/` に git のサブモジュールとして使うので、`git clone --recurse-submodules` で取ってきてください（取ってきたあとなら `git submodule update --init`）。

```powershell
cd apps\mto-app\ui
npm ci
npm run build
cd ..\..\..
.\scripts\fetch-ffmpeg.ps1
cargo build
.\scripts\verify.ps1
```

`fetch-ffmpeg.ps1` は、版を固定した LGPL 版の FFmpeg（約 180MB、SHA-256 で確認）を `ffmpeg\` に取ってきます。`cargo build` がそれをプログラムの隣に写します。なくてもビルドはでき、使えないのは変換だけです。

`verify.ps1` は、画面のページのビルド、書式と lint の確認、全体のビルド、テスト、[ルール](CONTRIBUTING_JP.md#ルール)の確認をまとめて行います。編集しながら画面を動かすときは、次を実行します（ページは編集するたびに読み込み直されます）。

```powershell
cd apps\mto-app
.\ui\node_modules\.bin\tauri.cmd dev
```

インストーラーを作るとき（`fetch-ffmpeg.ps1` のあとで。`target\release\bundle\nsis\` にできます）。足している設定ファイルが、FFmpeg をインストーラーに入れます：

```powershell
cd apps\mto-app
.\ui\node_modules\.bin\tauri.cmd build --config tauri.installer.conf.json
```

| パス | 内容 |
| --- | --- |
| `crates/mto-core` | 並べ方、ライブラリの読み込み、機器の目印、形式の判定、変換、同期、CD の取り込み（Disc ID、MusicBrainz、FLAC）。Windows のコードは含みません |
| `crates/mto-device` | Windows の機器操作。ドライブ、Windows Portable Devices 経由の MTP、AOA（スマホ側アプリと USB でつなぐ）、CD の読み取り |
| `crates/mto-cli` | `mto` コマンド（試作） |
| `apps/mto-app` | 画面。Tauri と、`ui/` の React + Fluent UI のページ |
| `apps/mto-android` | AOA 経路のスマホ側アプリ MTO Link（Kotlin）。`.\gradlew.bat :app:assembleDebug` でビルド（JDK 17 と Android SDK が必要）。Android 5.0〜10 向けの MTO Link Retro も同じコードから作る（`assembleRetroDebug`） |
| `third_party/aoa-link`、`third_party/winusb-swap` | サブモジュール。[aoa-link](https://github.com/Capitata-dev/aoa-link)（AOA のつながり。PC とスマホ）と [winusb-swap](https://github.com/Capitata-dev/winusb-swap)（Windows で一時的に WinUSB を付ける） |
| `docs` | 設計のメモ：[機器の見分け方と登録](docs/device-registration.md)、[並べ方](docs/device-layout.md)、[AOA 経路](docs/aoa-route.md) |
| `scripts` | `verify.ps1`、FFmpeg を取ってくる `fetch-ffmpeg.ps1`、サードパーティーの一覧を `third_party/` に書き出す `third-party.ps1` |

## 貢献

不具合の報告、アイデア、プルリクエストを受け付けています。[貢献について](CONTRIBUTING_JP.md)を参照してください。

## ライセンス

ソースコードは [Functional Source License 1.1](LICENSE.md)（FSL-1.1-ALv2）で公開しています。競合する商用製品にする場合を除き、使用、変更、共有ができます。各リリースは、公開から2年後に Apache 2.0 になります。詳しくは[ライセンスについて](LICENSING.md)と[サードパーティーの表示](THIRD_PARTY_NOTICES.md)を参照してください。

Music Take-Out は [Capitata](https://capitata.dev) と[貢献者](CONTRIBUTORS.md)が作っています。
