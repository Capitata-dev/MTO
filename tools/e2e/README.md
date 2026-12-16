# tools/e2e — アプリを通しで試す道具

Music Take-Out の本物のアプリ（`target/debug/music-take-out.exe`）を、テスト用に分けた状態で起動します。そのうえで、画面の操作と結果の確認を、コマンドとシナリオで行います。ふだん使っている設定やライブラリ、本物の機器には触れません。

## 用意

- `cargo build -p mto-app`。`tauri dev` が動いていれば、それが作った exe を使います。
- 画面は Vite（`localhost:5174`）から読みます。Vite が動いていなければ、この道具が起動します。
- 曲を作るのに、リポジトリの `ffmpeg/ffmpeg.exe` を使います。

追加で入れるものはありません（Node 22 以降の標準機能だけで動きます）。

## 分け方

| もの | 置き場所 | 仕組み |
|---|---|---|
| 設定・控え・キャッシュ | `target/e2e/home` | `LOCALAPPDATA` をここに向ける |
| 機器 | `target/e2e/devices/<名前>` | `MTO_TEST_DEVICES`。各フォルダーが取り外せるドライブに見える。本物の機器（ドライブ・MTP・スマホ）は見えない |
| 曲 | `target/e2e/library` | FFmpeg のサイン波に、タグとジャケットを付けたもの（5枚・17曲。2枚組・96 kHz/24 bit・MP3 を含む） |
| 通知 | `target/e2e/home/MusicTakeOut/test-notifications.log` | 画面には出さない |
| 音 | — | 再生は進むが、音は出さない（排他モードも使わない） |
| 窓 | 画面の外 | 描画は止めない。`MTO_TEST_SHOW=1` なら、ふつうに出す |
| 画面の操作 | WebView2 のリモートデバッグ（ポート 9333） | JavaScript の実行・画面撮影・マウス操作 |

機器のフォルダーの名前を `_` で始めると、外れた状態になります（`plug` と `unplug` で切り替えます）。フォルダーの隣に `<名前>.capacity` を置いて容量をバイト数で書くと、空きは「容量 − 中身」になります。

## コマンド

```powershell
node tools/e2e/mto.mjs test                 # シナリオを全部流す（名前を並べれば、それだけ）
node tools/e2e/mto.mjs start [--fresh]      # テスト用のアプリを起動
node tools/e2e/mto.mjs stop                 # 止める
node tools/e2e/mto.mjs reset                # 止めて、設定・機器・曲を全部消す
node tools/e2e/mto.mjs eval "mto.text()"    # 画面で JavaScript を動かす
node tools/e2e/mto.mjs click "同期"          # 文字か aria-label が一致する要素（なければ CSS セレクター）を押す
node tools/e2e/mto.mjs drag "[data-album] button" ".dvb"   # マウスでドラッグ
node tools/e2e/mto.mjs shot target/e2e/a.png # 画面を撮る
node tools/e2e/mto.mjs plug TestDAP [容量]   # 機器をつなぐ
node tools/e2e/mto.mjs unplug TestDAP        # 機器を外す
node tools/e2e/mto.mjs files TestDAP         # 機器の中のファイル
node tools/e2e/mto.mjs notifications        # 出た通知
node tools/e2e/mto.mjs log                  # アプリの標準出力・標準エラー
```

`eval` の中では、次の手助けが使えます。

- `mto.find` / `mto.click` / `mto.has` / `mto.text` / `mto.center`
- `mto.choose(欄の名前, 選択肢)`
- `mto.type(欄, 文字)` / `mto.key(キー)`
- `mto.invoke(命令, 引数)`：アプリの Rust の命令を直接呼ぶ

シナリオの `t` には、動きを確かめる録画もあります。

- `t.record(フォルダー)`：画面が描き直されるたびに 1 コマずつ保存する。返る関数を呼ぶと止まる
- `t.sheet(フォルダー, 出力.png, { from, to, count, cols, crop })`：その間のコマを時刻の順に並べて 1 枚にする（コマ送りの代わり）

## インストーラーで入れたアプリを試す

環境変数 `MTO_E2E_EXE` に入れた exe を指すと、写しではなくその exe をその場で起動します。FFmpeg の場所は教えないので、同梱の FFmpeg が見つかるかも確かめられます。

```powershell
$env:MTO_E2E_EXE = "$env:LOCALAPPDATA\Music Take-Out\music-take-out.exe"   # ふつうに入れたときの場所
node tools/e2e/mto.mjs test first-sync playback search
```

## シナリオ

`scenarios/*.mjs` は、`export default async function (t)` を一つ持ちます。`t` で使えるものは次のとおりです。

- アプリ：`start` / `reset` / `evaluate` / `waitFor` / `drag` / `screenshot`
- 機器：`plug` / `unplug` / `deviceFiles`
- そのほか：`notifications` / `sleep`

`scenarios/lib.mjs` には次の手助けがあります。

- `step`：段階ごとに時間を測る。
- `check`：条件を確かめる。
- `freshApp`：新しく起動して、ライブラリを選ぶ。
- `registerDevice`
- `playerState`

| シナリオ | 確かめること |
|---|---|
| `first-sync` | ライブラリを選ぶと、アルバムが並ぶ |
| | 機器をつなぐと登録の画面が出る。登録しただけでは曲を送らない |
| | アルバムをドラッグして同期すると、曲が入り、割合は戻らない |
| | 外すと機器の欄が閉じる |
| `mixes` | おすすめのまとめは、押しても流さず一覧を開く |
| | 「再生」を押すと 1 曲目から流れる |
| `sync-all` | 「同期するアルバム」を「すべて」にすると、全曲が入る |
| `reconnect` | 登録の解除はキャンセル付きの警告で確かめる。解除してつなぎ直すと、入っているアルバムを引き継ぎ、何も削除しない |
| `device-import` | PC から消したアルバムが「PC にないアルバム」に出る（PC にあるものは出ない）。取り込むとライブラリに戻り、機器の曲は送り直しも削除もしない |
| `resume` | 起動し直すと、前回の列・曲・位置・音量・リピートが一時停止のまま戻り、「再生」でその位置から鳴る |
| `files` | ライブラリの外の曲・フォルダーを落とすとライブラリにコピーされ（同じ曲は増えない）、右クリックの「削除…」で確認のあとごみ箱へ移る。鳴らしている曲は止まる |
| `paste-titles` | アルバムの情報の「曲名を貼り付け」で、番号や長さの付いた一覧から曲名だけを取り出して並び順に当てはめる。曲数が合わないと適用できない。適用でタグとファイル名が変わる |
| `eject` | 同期完了のカードと機器の右クリックに「取り外す」が出て、押すと取り外され（試験では抜いたのと同じ）、「安全に取り外せます」と出る |
| | 「ドラッグして追加したアルバム」に戻しても、機器の曲は消えない |
| `space` | 空きが足りない機器では、同期を押せず「空き容量が足りません」が出る |
| `background` | ウィンドウを閉じてもアプリは終わらず、初めて閉じたときだけ通知で知らせる |
| | 閉じたまま「同期する」機器をつなぐと、同期して「同期完了」を通知する |
| | 閉じると再生は一時停止する（開き直して確かめる） |

失敗すると、そのときの画面を `target/e2e/shots/fail-<名前>.png` に残します。

## 押せる範囲の点検

```
node tools/e2e/mto.mjs run tools/e2e/audit-all.mjs
```

16 の画面をたどり、押せる物（ボタン・リンク・入力欄と、クリック・ダブルクリック・ドラッグを受ける要素）をすべて拾って測る。結果は `target/e2e/audit/`。

- `<画面>.json` と `.png`：範囲の大きさ・となりとの間と重なり・カーソル・Tab で届くか・名前。赤は問題、黄はドラッグの元、紫は指のカーソルなのに押せない物。
- `<画面>-tab.json` と `-tab.png`：本物の Tab キーで止まる順番と、選んだときに見た目が変わるか。
- `<画面>-hover.json`：本物のマウスを乗せたときに見た目が変わるか。
- `summary.md`：まとめ。

決まりはデザイン案の「操作の決まり（新しい構成）」の板。

## 表記の点検

```
node tools/e2e/wording.mjs
```

`design/ui-text.md` の「書き方」と言葉の決まりに合っているかを見る。結果は `target/e2e/audit/wording.md`。

- text.ts の日本語の文言と、`audit-all.mjs` が残した画面の文字（`<画面>-text.json`）の決まり違い（「〜してください」、数字と単位の間、「·」の前後、「デバイス」「キュー」など）。
- 同じ意味の言葉の揺れ、「…」ありとなしの揺れ。
- どこからも使われていない text.ts のキー。
- ui-text.md（と ui-text-v4.md）にない文言。
