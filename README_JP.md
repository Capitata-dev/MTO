<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="docs/images/header-dark.png">
    <img src="docs/images/header-light.png" alt="Music Take-Out" width="600">
  </picture>
</p>

<p align="center">
  DAP、Android スマートフォン、SD カードなど、多くの機器に<br>
  PC の音楽ライブラリを自動で転送できる、Windows 用の音楽プレーヤーです。
</p>

<p align="center">
  <a href="README.md">English</a> ·
  <a href="#インストール">インストール</a> ·
  <a href="#ビルド">ビルド</a> ·
  <a href="https://capitata.dev">capitata.dev</a>
</p>

<p align="center">
  <img src="docs/images/hero-ja.png" alt="PC の Music Take-Out のホーム画面。右の欄に、接続中の DAP M0 Pro の同期の内容が表示されている。隣の Android スマートフォンには、MTO Link Retro の画面が表示されている" width="800"><br>
  <sub>接続中の DAP と同期の内容</sub>
</p>

機器を PC に接続すると、ライブラリの曲をその機器に同期できます。機器ごとのフォルダーの整理や形式の変換は、Music Take-Out が自動で行います。処理はすべて PC の中で完結し、アカウントの登録は不要です。

## 主な機能

### DAP にもスマートフォンにも、自動で転送

PC に接続した機器に、ライブラリの曲を同期できます。対応する機器と接続の方法は次のとおりです。

- **DAP、SD カード、USB メモリ:** USB ストレージとして接続します。
- **Android スマートフォンと、MTP に対応した DAP:** 機器の USB の設定で「ファイル転送」を選び、MTP で接続します。
- **MTO Link をインストールした Android スマートフォン:** USB の設定を「充電のみ」から変えずに、Android Open Accessory で接続します。

機器を接続すると、同期で追加・削除される曲と、同期後の空き容量を確認できます。同期するアルバムは、機器ごとに「ドラッグして追加したアルバム」と「すべてのアルバム」から選べます。2 回目以降の同期では、前回の同期のあとに追加・変更された曲だけを転送します。機器を接続したときの動作は、「何もしない」「同期の内容を表示」「自動で同期」から選べます。ウィンドウを閉じても Music Take-Out は通知領域で動作し続けるので、機器を接続するだけで同期を開始できます。Windows の起動時に開くこともできます。どちらも設定で変更できます。

USB で接続した機器にあって PC にないアルバムは、手動で追加したものも含めて、機器の欄に表示されます。ライブラリに取り込むと、機器の曲はそのままの場所で、以後の同期の対象になります。

USB ストレージとして接続した機器は、同期完了の表示や通知の「取り外す」から、そのまま安全に取り外せます。

一度登録した機器は、ドライブ文字や接続する USB ポートが変わっても、同じ機器として自動で識別します。

<p align="center">
  <img src="docs/images/syncing-ja.png" alt="同期中の機器の欄" width="720"><br>
  <sub>同期中</sub>
</p>

### 機器で再生できる形式に自動で変換

PC のライブラリの曲を機器に転送するとき、機器で再生できない形式の曲は、Music Take-Out が自動で変換します。機器ごとに、再生できる形式と音質を設定できます。音質は「元のまま」「FLAC にそろえる」「MP3 320 kbps」「Opus 160 kbps」から選べます。

「元のまま」を選んだ場合は、機器で再生できない曲だけを変換し、それ以外の曲は元のファイルのまま転送します。たとえば、ALAC の曲は FLAC に変換し、DSD に対応していない DAP には、DSD の曲を 24 bit / 176.4 kHz の FLAC に変換して転送します。非可逆圧縮の曲を、別の非可逆圧縮の形式に変換し直すことはありません。変換したファイルは PC に保存しておき、次の同期で再利用します。

<p align="center">
  <img src="docs/images/register-ja.png" alt="新しい機器を登録する画面" width="720"><br>
  <sub>新しい機器を登録</sub>
</p>

### 整理されたフォルダーと、正しく表示されるタグ

Music Take-Out は、機器に転送する曲を `アルバムアーティスト/アルバム/01 曲名.flac` の形のフォルダーに保存します。複数枚組のアルバムでは、ファイル名を `1-01 曲名.flac` のようにディスク番号から始めます。

PC のライブラリの曲のタグは、Shift_JIS で書かれたものや、Music Center が WAV ファイルに書き込んだものも正しく読み取ります。機器に転送する曲には UTF-8 のタグを書き込むため、機器でも曲名やアーティスト名が文字化けせずに表示されます。

### ほかの方法で保存した曲はそのまま

Music Take-Out は、自身が転送した曲の一覧を機器に記録し、上書きや削除はその一覧にある曲だけに行います。ほかのアプリや手作業で機器に保存した曲は、同期で変更や削除をしません。また、PC のライブラリの曲は、転送や変換のときも変更しません。

### Android スマートフォンは「充電のみ」のままでも同期

<img src="docs/images/phone-ja.png" alt="Android スマートフォンの MTO Link Retro の画面。曲数と前回の同期の内容が表示されている" width="180" align="right">

Android スマートフォンに専用アプリ MTO Link をインストールすると、USB の設定を「充電のみ」から変えずに、PC に接続するだけで同期を開始できます。MTO Link は、Android Open Accessory を使って PC と USB で通信します。同期の前には、スマートフォンと PC のどちらからでも「今すぐ同期」または「今回は同期しない」を選べます。

初めて接続するときは、PC に表示される 6 桁の数字を MTO Link に入力して、PC とスマートフォンをペアにします。2 回目以降の接続では、ペアにした PC とだけ通信します。MTO Link はインターネットに接続しません。

MTO Link は Android 11 以降に、MTO Link Retro は Android 5.0〜10 に対応しています。入手の方法は[インストール](#mto-link)を参照してください。MTO Link をインストールしていないスマートフォンも、USB の設定で「ファイル転送」を選べば、MTP で同期できます。

<br clear="right">

### PC での再生と CD の取り込み

Music Take-Out は、PC の音楽ライブラリを再生する音楽プレーヤーとしても使えます。アルバム、アーティスト、プレイリスト、自動更新プレイリストから曲を再生できます。音声は WASAPI の共有モードと排他モードで出力でき、アップサンプリングにも対応しています。キーボードのメディアキーでも操作でき、再生中の曲は、Windows のメディアの表示にジャケット付きで表示されます。次に起動したときは、前回の続きから再生できます。ホームには、聴いた記録から作る「最近再生した曲」「よく聴く曲」「アーティストのミックス」が並びます。

CD は FLAC 形式でライブラリに取り込めます。曲名とジャケットは、MusicBrainz と Cover Art Archive から自動で取得します。MusicBrainz にない CD は、ウェブページなどからコピーした曲名の一覧を「曲名を貼り付け」で一括適用できる（番号や長さは自動で除去します）ほか、任意の [CDDB 互換サーバー](docs/cddb-ja.md)を設定して照合することもできます。

エクスプローラーから曲やフォルダーをドラッグすると、ライブラリにコピーされます。不要になった曲やアルバムは、右クリックの「削除…」でごみ箱に移動できます。

<table>
  <tr>
    <td width="50%"><img src="docs/images/album-ja.png" alt="アルバムの画面"></td>
    <td width="50%"><img src="docs/images/cd-ja.png" alt="CD の取り込みの画面"></td>
  </tr>
  <tr>
    <td><sub>アルバム</sub></td>
    <td><sub>CD の取り込み</sub></td>
  </tr>
</table>

## プライバシー

Music Take-Out は、アカウントを必要とせず、利用状況に関するデータを送信しません。既定でインターネットに接続するのは、曲名とジャケットを MusicBrainz と Cover Art Archive から取得する場合に限られます（利用者が設定で [CDDB サーバー](docs/cddb-ja.md)を指定した場合は、そのサーバーへの照合も含みます）。CD を取り込むときに送信する情報は CD の Disc ID と目次情報のみで、利用者を識別する情報は含まれません。アルバムを検索するときは、アルバム名とアーティスト名を送信します。保存するデータとその場所は、[プライバシーについて](PRIVACY.md)に記載しています。

## インストール

### Music Take-Out

[Releases](https://github.com/Capitata-dev/MTO/releases/latest) から `Music.Take-Out_0.1.4_x64-setup.exe` をダウンロードして実行してください。

- 対応 OS は Windows 11 です。
- インストールには管理者権限が必要です。
- 変換に使用する FFmpeg（LGPL 版）が同時にインストールされます。

インストーラーはコード署名されていないため、初回の実行時に Windows SmartScreen の警告が表示される場合があります。

### MTO Link

スマートフォンを PC に接続し、Music Take-Out の「MTO Link をインストール…」から Android のバージョンを選ぶと、QR コードが表示されます。スマートフォンのカメラで読み取って、ダウンロードしてください。[Releases](https://github.com/Capitata-dev/MTO/releases/latest) からもダウンロードできます。

| Android | アプリ | ファイル |
| --- | --- | --- |
| 11 以降 | MTO Link | `MTO-Link.apk` |
| 5.0〜10 | MTO Link Retro | `MTO-Link-Retro.apk` |

<p align="center">
  <img src="docs/images/link-pick-ja.png" alt="スマートフォンの Android のバージョンを選ぶ画面" width="49%">
  <img src="docs/images/link-qr-ja.png" alt="MTO Link の QR コードと手順" width="49%"><br>
  <sub>MTO Link をインストール</sub>
</p>

## ビルド

Windows 11、Rust の stable 版と MSVC ツールチェーン、C++ のワークロードと CMake ツールを含む Visual Studio Build Tools、Node.js が必要です。サブモジュールも含めてクローンしてください（`git clone --recurse-submodules`）。

```powershell
cd apps\mto-app\ui
npm ci
npm run build
cd ..\..\..
.\scripts\fetch-ffmpeg.ps1
cargo build
.\scripts\verify.ps1
```

`fetch-ffmpeg.ps1` は、バージョンを固定した LGPL 版の FFmpeg を `ffmpeg\` にダウンロードします。FFmpeg がない場合もビルドはできますが、変換は使用できません。`verify.ps1` は、ビルド、テスト、[開発のルール](CONTRIBUTING_JP.md#ルール)の確認をまとめて実行します。

開発中に画面を起動するには、`apps\mto-app` で `.\ui\node_modules\.bin\tauri.cmd dev` を実行します。

インストーラーは、`fetch-ffmpeg.ps1` を実行したあとで、次のコマンドで作成します。`target\setup\` に作成されます。

```powershell
cargo build --release --bin winusb-swap --manifest-path third_party\winusb-swap\Cargo.toml
.\scripts\build-setup.ps1
```

MTO Link は、`apps\mto-android` で `.\gradlew.bat :app:assembleStandardDebug` を実行して作成します。MTO Link Retro は `assembleRetroDebug` で作成します。JDK 17 と Android SDK が必要です。

| パス | 内容 |
| --- | --- |
| `crates/mto-core` | 並べ方、ライブラリの読み込み、機器の目印、形式の判定、変換、同期、設定、CD の取り込み。Windows に依存するコードは含みません。 |
| `crates/mto-device` | Windows での機器の操作。ドライブ、Windows Portable Devices による MTP、MTO Link との AOA 通信、モバイル連携、CD の読み取り。 |
| `crates/mto-cli` | `mto` コマンド。 |
| `apps/mto-app` | Music Take-Out の画面。Tauri と React。 |
| `apps/mto-setup` | インストーラーとアンインストーラー。Rust で作り、画面は WebView2 で表示します。 |
| `apps/mto-android` | MTO Link と MTO Link Retro。Kotlin。 |
| `third_party/aoa-link`、`third_party/winusb-swap` | サブモジュール。[aoa-link](https://github.com/Capitata-dev/aoa-link) は PC とスマートフォンの AOA 通信、[winusb-swap](https://github.com/Capitata-dev/winusb-swap) は Windows での WinUSB ドライバーの一時的な割り当て。 |
| `tools/e2e` | アプリ全体のテスト。 |
| `scripts` | コードの確認、FFmpeg のダウンロード、サードパーティーの一覧の作成のスクリプト。 |

## 貢献について

不具合の報告、アイデア、プルリクエストをお待ちしています。詳しくは[貢献について](CONTRIBUTING_JP.md)を参照してください。

## ライセンス

ソースコードは [Functional Source License 1.1](LICENSE.md)（FSL-1.1-ALv2）の下で公開しています。競合する商用製品への利用を除き、使用、変更、再配布が可能です。各リリースのライセンスは、公開日から 2 年を経過すると、自動的に Apache License 2.0 に変更されます。正式な条件は、英語の各文書と[ライセンスについて](LICENSING.md)、[サードパーティー通知](THIRD_PARTY_NOTICES.md)に記載しています。

Music Take-Out は [Capitata](https://capitata.dev) と[貢献者](CONTRIBUTORS.md)が開発しています。

<p align="center">
  <a href="https://capitata.dev">
    <picture>
      <source media="(prefers-color-scheme: dark)" srcset="docs/images/capitata-dark.png">
      <img src="docs/images/capitata-light.png" alt="Capitata" width="160">
    </picture>
  </a>
</p>
