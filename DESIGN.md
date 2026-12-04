---
version: alpha
name: Sumi / image-desk
description: image-desk の画面の意匠。Sumi と Kinari を使う。
colors:
  primary: "#9a6a00"
  accent: "#9a6a00"
  accent-subtle: "rgba(154, 106, 0, 0.10)"
  surface: "#faf6ef"
  surface-raised: "#fffdf8"
  on-surface: "#3a2f28"
  muted: "#6f6257"
  border: "#e3d9c9"
  scrim: "rgba(58, 47, 40, 0.4)"
  link: "#14506e"
  danger: "#9c2b1d"
  wash-base: "#f6efe0"
  hover-1: "rgba(154, 106, 0, 0.10)"
typography:
  title:
    fontFamily: system-ui
    fontSize: 17px
    fontWeight: 600
    lineHeight: 1.3
  body:
    fontFamily: system-ui
    fontSize: 16px
    fontWeight: 400
    lineHeight: 1.6
  body-sm:
    fontFamily: system-ui
    fontSize: 14px
    fontWeight: 400
    lineHeight: 1.5
  label:
    fontFamily: system-ui
    fontSize: 15px
    fontWeight: 500
    lineHeight: 1.2
  caption:
    fontFamily: system-ui
    fontSize: 12px
    fontWeight: 400
    lineHeight: 1.4
rounded:
  sm: 6px
  md: 8px
  lg: 12px
  full: 9999px
spacing:
  sp-1: 4px
  sp-2: 8px
  sp-3: 12px
  sp-4: 16px
  sp-5: 24px
components:
  app-header:
    backgroundColor: "{colors.wash-base}"
    textColor: "{colors.on-surface}"
    height: 48px
  hairline:
    backgroundColor: "{colors.border}"
    height: 1px
  button:
    backgroundColor: "{colors.surface-raised}"
    textColor: "{colors.on-surface}"
    typography: "{typography.label}"
    rounded: "{rounded.sm}"
    padding: 8px
  button-hover:
    backgroundColor: "{colors.hover-1}"
  select:
    backgroundColor: "{colors.surface-raised}"
    textColor: "{colors.on-surface}"
    typography: "{typography.body}"
    rounded: "{rounded.sm}"
    padding: 8px
  icon-button:
    backgroundColor: "{colors.surface-raised}"
    textColor: "{colors.on-surface}"
    rounded: "{rounded.sm}"
    size: 36px
  modal:
    backgroundColor: "{colors.surface-raised}"
    textColor: "{colors.on-surface}"
    rounded: "{rounded.lg}"
    padding: 16px
  modal-scrim:
    backgroundColor: "{colors.scrim}"
  radio-selected:
    backgroundColor: "{colors.accent-subtle}"
    rounded: "{rounded.sm}"
  state:
    backgroundColor: "{colors.surface}"
    textColor: "{colors.muted}"
    typography: "{typography.body-sm}"
  state-error:
    backgroundColor: "{colors.surface}"
    textColor: "{colors.danger}"
    typography: "{typography.body-sm}"
  link:
    backgroundColor: "{colors.surface}"
    textColor: "{colors.link}"
  spinner:
    textColor: "{colors.accent}"
    size: 18px
---

# image-desk

## Overview

静止画の元ネタを短い手順で大量に引き、当たりを選んで仕上げる道具の画面である。
主役は生成された画像と、その選別の操作とする。設定や説明は必要な操作から開く。
情報を足す前に、既存の表示で分かるか、操作時だけ示せば足りるかを判断する。

本書は `rust-svelte-template` の共通原本から派生し、以後はこの製品が所有する。
原本の更新を自動で取り込まない。使わない部品と説明例は残さない。
アクセントは現在、原本の明暗の組を使っている。製品固有の組へ変えるときは本書と
`client/src/global.sass`、ランチャーの `crates/launcher/src/ui/theme.rs` を同時に変える。
テーマの保存キーは `image-desk:theme` とする。
Windows で ComfyUI とサーバーを導入・起動するランチャーは GPUI のネイティブ窓で、
同じtokenを使う。窓に固有の規則は [Launcher](#launcher) に置く。

## Colors

暗色はSumi、明色はKinariとする。Sumiから設計し、両方で検証する。
色は `client/src/global.sass` のCSS変数を使う。frontmatterはKinariの値を持つ。

| 役割 | Kinari | Sumi |
|---|---|---|
| surface | #faf6ef | #191919 |
| surface-raised | #fffdf8 | #232323 |
| on-surface | #3a2f28 | #e6e6e6 |
| muted | #6f6257 | #9a9a9a |
| border | #e3d9c9 | #333333 |
| accent / primary | #9a6a00 | #e0a800 |
| accent-subtle | rgba(154,106,0,.10) | rgba(224,168,0,.15) |
| link | #14506e | #7fdbff |
| danger | #9c2b1d | #ff6b6b |
| scrim | rgba(58,47,40,.4) | rgba(0,0,0,.6) |
| wash-base | #f6efe0 | #232323 |
| hover-1 | rgba(154,106,0,.10) | #333333 |

`primary` はlint用に `accent` と同値を持つ。製品の色名はaccentを使う。
背景・補助情報・通常操作は無彩色を基本とする。画像の周りに色の付いた面を置かない。
帯にはwash、ホバーにはhoverの変数を使い、accent-subtleを直接流用しない。
アクセントは主操作・フォーカス・小さな選択表示・処理中のスピナーに使う。
塗りつぶす主操作は画面に最大1つとする。
色の意味は文字・形・アクセシビリティ属性でも示す。
通常文字は両テーマでWCAG AAの4.5:1以上を保つ。

### テーマの状態

`:root` をSumiの値と `color-scheme: dark` にする。
`data-theme="light"` でKinari、`data-theme="dark"` でSumiを明示指定する。
自動では属性と保存キーを削除し、OSの `prefers-color-scheme` に従う。
Kinariの明示指定とOS委任は同じSass mixinから出力し、`color-scheme: light` を設定する。
設定はlocalStorageへ保存し、初回描画前に適用する。

## Typography

書体はsystem-uiとし、Webフォントを追加しない。サイズ・太さ・行高はfrontmatterの5役割を使う。
タイトルは1行で省略し、本文は16px以上とする。補助文は14px、ラベルは15px、注記は12pxを使う。
階層は色と太さで示し、独自サイズを増やさない。

## Layout

### 内容と補助情報

生成した画像を最初の画面で見せる。現在地・選択・件数が既存の表示で分かるなら、説明帯を追加しない。
主要操作は対象の近くへまとめ、ヘルプ・確認・詳細説明は必要な操作から開く。
異常時の通知は必要だが、通常時に空の通知領域を予約しない。
縦方向はページの通常スクロールを使う。mainに独立した縦スクロール領域を作らない。

### 画面の骨組み

- app headerは全幅・高さ48px・stickyとし、wash-baseと1pxの下境界を使う。
  左にホームへ戻るアプリ名、右に36pxのメニューボタンを置く。headerの操作対象はこの2つだけとする。
  裏で進む処理（辞典の取得など）は、その間だけメニューボタンの左にmutedの14pxの短い状態と
  スピナーで示す。操作は持たせない。
- 画面はそれぞれ自分のパスを持つ。再読み込みでは同じ画面に戻り、ブラウザの「戻る」で前の画面へ戻る。
  画面を移ったら、その画面の見出しか、前に操作していた所へフォーカスを置く。
- 本文の列は中央配置で最大720pxとする。左右の余白は12px、上下は狭幅16px・広幅24pxとする。
  画像の一覧がこの幅で足りない画面は、その画面の規則を本書へ足してから広げる。
- ガチャの画面は幅1024px以上で2列にする。左は入力の列で400px、右は絵の列で残りを使う。
  絵の列は先頭に本番の帯、その下にガチャを新しい順に置く。2列の間は24px、全体は最大1600pxとする。
  1024px未満は1列とし、入力、本番、ガチャの順に縦に並べる。
- サーバーへの問い合わせ中は控えめな14pxの文字とスピナーを示す。
  失敗時はdanger色の短い説明と再試行を示す。
- ブレークポイントは768px、2列にする画面は1024pxとする。幅320px以上でページを横にはみ出させない。
  余白は4/8/12/16/24pxを使う。通常ボタンの横14pxは部品固有の値とする。

## Elevation & Depth

階層は面の濃淡と1pxの境界で示す。
影はメニューとモーダルの `0 8px 32px rgba(0,0,0,.25)` だけに使う。
フォーカスは共通の `:focus-visible` に2pxのaccent色の輪郭と2pxの間隔を設ける。

## Shapes

角丸は小部品6px、モーダルとメニュー12pxとする。同じ操作部品で角丸を混ぜず、円形ボタンを作らない。

## Components

### アイコン

`client/src/lib/Icon.svelte` を辞書の正とする。絵文字や文字記号をアイコンの代わりに使わない。
SVGは24×24、currentColorの2px線、丸い端と角、通常は塗りなしとする。
サイズは1.2emで文字の基準線にそろえる。列挙には `ICON_NAMES` を使う。
未使用だけを理由に辞書項目を削らない。汎用的な追加は共通原本の辞書へも提案する。

### メニューとテーマ設定

メニューは右上のボタンに接するドロップダウンとする。
上端をheader下端、右端をボタン右端へそろえる。最小幅180px、1pxの枠と12pxの角丸を使う。
背景はsurface-raised、項目は全幅の行とし、余白は上下8px・左右12pxを使う。
メニューにscrimは付けない。背面の透明な閉じるボタンで外側クリックを受ける。
Escでも閉じ、フォーカスをメニューボタンへ戻す。開閉は `aria-expanded` に反映する。
先頭は「テーマ設定」、次にキー操作の一覧、以降は製品の画面リンクとする。ホーム項目は置かない。
今いる画面のリンクは `aria-current` を付け、左に2pxのaccentの線で示す。
フォーカスがメニューの外へ出たら閉じる。

テーマ設定は中央のモーダルで開く。
自動・ライト・ダークの3つのラジオにmonitor/sun/moonのアイコンを使う。
選択は即時反映し、確認できるようモーダルを閉じない。
閉じるボタン・Esc・scrimで閉じ、メニューボタンへフォーカスを戻す。

### 操作部品

- 通常ボタンはsurface-raised、1px枠、6px角丸、上下8px・左右14pxの余白とする。
  ホバーはhover-1、無効時は不透明度50%でポインターを付けない。
- 塗る主ボタンはaccentの面にsurface-raisedの文字で、高さ44px以上・列の全幅とする。
  押した後の送信中はスピナーを添え、二度送らない。
- 入力欄と複数行の入力欄はsurfaceの面、1px枠、6px角丸、16pxの文字、高さ44px以上とする。
  ラベルは15pxで上に置く。フォーカスでは枠をaccentにし、共通のリングも付ける。
  入力の誤りは枠をdangerにし、欄の下にdangerの14pxで直し方を書く。
  数の欄は単位と範囲を欄のラベルと検査で示し、説明文を常設しない。
- 選択欄はネイティブの `select` とし、列の全幅・高さ44px以上・16pxの文字で、
  ボタンと同じ面・枠・角丸を使う。分類は `optgroup` で示す。
  選べない項目は消さずに無効にし、理由を短い語で項目名に添える。
- 静かなアイコンボタンは透明背景の36px四方とする。名前は `aria-label` と `title` に持つ。
  使えない時は消さずに無効にする。
- モーダルは中央配置、12px角丸、16px余白とscrimを使う。
  閉じるボタン・Esc・scrimで閉じ、内容は内部でスクロールできる最大80dvhとする。
  幅は操作だけのもの360px、絵を見せるもの760px、絵を大きく見せるものは最大1240px
  （いずれも左右に16pxずつ残す）とする。重なった時は一番上のものだけがキーを受ける。
  開いた時は印の付いた部品か最初の部品にフォーカスを置き、Tabは中で巡る。
  フォーカスのある部品が消えたら、次に押す部品へ移す。削除の確認はキャンセルにフォーカスを置いて開く。
- 動きは150ms以下の高さ・透明度の変化とスピナーに限る。
  `prefers-reduced-motion: reduce` では両方を止める。

### 絵の並び

- 候補は幅128pxの升に8px間隔で並べ、升の高さはそのガチャの縦横比にする（余白の帯を作らない）。
  3つ並ばない幅（424px未満）では1行3つで列の幅を分ける。
  升はsurface-raisedの面・1px枠・6px角丸とし、絵は升いっぱいに置く。
- 列はガチャごとに作り、見出しの右端を最後の列の右端にそろえる。
- まだ描けていない升も同じ大きさで場所を持つ。描いている升にはスピナー、取り消した升と
  失敗した升には短い語を置き、失敗は理由を3行までdangerで添える。状態は升の名前にも書く。
- 候補の右上には本番の状態を24px四方の小さなアイコンで示す。完成はaccentの枠とアイコンにする。
- 本番は高さ128pxの升を横1行の帯に並べ、升の幅は絵の縦横比にする。帯の中だけ横に送り、
  本番が増えてもガチャを押し下げない。フォーカスした升は輪郭ごと帯の中に見えるまで送る。
- 空の一覧には、何の一覧が空なのかと、どうすれば並ぶのかを1文で書く。
- 一つのまとまりの見出しは1行に省略した本文と、mutedの14pxで条件・時刻・進み具合を並べ、
  操作はアイコンボタンで右に置く。
- 拡大では下書きを元の大きさ（長辺384px）まで、生成条件の一覧と並べて見せる。
- 本番は窓の高さに収め、ダイアログに縦のスクロールを出さない。条件の列は横に並べ、
  絵の上に置くと明らかに大きくなる時だけ、操作を絵の上、条件を下に置く。原寸の切り替えでは枠の中で縦横に送り、
  操作は見える範囲に残す。

### 設定の画面

- 本文の列（最大720px）に、区画を見出し（title）付きで縦に並べる。区画は増える前提とし、
  区画の中の操作はその区画の見出しの下にまとめる。
- 今の状態はmutedのラベルと値の2列の一覧（body-sm）で示す。読み取り専用の設定も同じ一覧に置き、
  何で決まるかを短く添える。
- 無いことが正常な物（取得していない辞典など）は、警告の色を使わずに状態として示す。
  失敗だけをdangerで示し、理由の全文と次にできる操作を並べる。
- 進み具合は高さ8px・6px角丸の帯で、地をborder、済んだ分をaccentで塗る。
  段階と量（MB・件）は帯の上に文字でも書く。
- 削除や取り消しのような戻せない操作は、確認のダイアログをキャンセルにフォーカスを置いて開く。

### 語を探す欄

- 入力欄の下に候補の一覧を開く。surface-raisedの面・1px枠・6px角丸・メニューと同じ影とし、
  高さは窓に合わせて内側で縦に送る。候補は高さ44px以上で、名前・日本語・読みを並べる。
- 選んでいる候補はhover-1の面と左の2pxのaccentの線で示し、`aria-activedescendant` で伝える。
- 上下の矢印で候補を移り、Enterで選ぶ。IMEの変換中のEnterでは選ばない。Escは一覧だけを閉じる。
- 選んだ語は辞典の値と自分の値を並べて見せる。空にした欄は辞典の値に戻る。

### キー操作

- 一覧は升を1つだけTabの順に入れ、h・j・k・lと矢印で升を移る。上下は見えている並びの
  1行分動き、本番の帯とガチャの間も含めて、端からは次の並びへ続ける。Enter・Spaceで拡大する。
- 拡大中は左右・上下のどちらでも前後の升へ移る（候補も本番も）。閉じたら最後に見ていた升へ
  フォーカスを戻す。移った後は押した向きのボタン、依頼した後は次へのボタンにフォーカスを置く。
- 入力欄の中のキーは入力に任せ、Ctrl（Command）+Enterで送り、Escで一覧へ戻る。
  送った後のEscは新しいガチャの最初の升へ戻る。狭い窓では送った後に新しいガチャを見える位置へ送り、
  その最初の升にフォーカスを置く。
  IMEの変換中、Alt・Ctrl・Commandを伴うキーは奪わない。
- 押し続けたEnterはボタンを押し直さず、フォームを送り直さない。
  何度も起きては困るキーの操作もキーリピートでは起こさない。
- フォーカスやページ内の移動で見せる部品は、固定のheaderの下に隠さない。
- メニューはフォーカスが外へ出たら閉じる。
- `?` でキー操作の一覧を開く（拡大の上にも開く）。一覧はその画面のキーだけを示す。
  内容は実装の表から作り、本書には書かない。升を移るキーはガチャの画面だけで働く。

## Launcher

ランチャーは純RustとGPUIで描くネイティブ窓で、WebViewを持たない。
色・余白・角丸・文字の役割は本書のtokenを使い、値は `crates/launcher/src/ui/theme.rs` の一箇所に置く。
書体はOSのUIフォントとし、Windowsでは日本語を持つYu Gothic UIを使う。

- アプリ名は窓のタイトルバーが示す。窓の中にheaderを置かない。
- 窓の最上部に状態の帯を置き、本文がスクロールしても動かさない。帯はsurface-raisedの面に下辺1pxの枠を引き、
  左右16px・上下12pxの余白を取る。左に動かすプログラムごとのランプ、右に全体へ効く主な操作（まとめて起動・
  ブラウザで開く）を並べ、狭い窓では次の行へ折り返す。押せない理由や足りない物があれば、その下にmutedの
  body-smの1文で書く。帯の操作も使えない間は場所を残す。本文のつまみは帯の下から始める。
- ランプは直径12pxの丸と「<名前> <状態名>」のbody-smの文字を並べる。応答している間はaccentで塗り、
  起動して応答を待つ間はaccentの輪、自ら終了したらdangerで塗り、止まっている・応答が無い間はmutedの輪にする。
  色だけで状態を伝えず、状態名を必ず書く。
- 本文は16pxの余白の1列とする。グループは見出し（title）・muted のbody-smの短い説明・内容の順に
  縦に並べ、グループ同士を24px空ける。窓より高いときは本文が縦にスクロールし、右端に幅6px・6px角丸の
  つまみ（mutedを不透明度60%、ホバーとドラッグ中は100%）で位置を示す。つまみはドラッグで動かせる。収まるときは出さない。
- 説明は、それが要る間だけ出す。済んだ後まで常設しない。
  最小の窓は360×300とし、この幅でも操作部品が左右16pxの余白の内に収まる。
- パスのような長い値はsurface-raised・1px枠・6px角丸の面に全文を出し、折り返す。省略しない。
- 通常ボタンはWebと同じ面・枠・角丸・余白とlabelの文字を使い、ホバーはhover-1とする。
  使えないボタンは場所を残して不透明度50%にし、フォーカスもクリックも受けない。
- 一つを選ぶ選択肢はボタンと同じ形で横に並べ、選んだ物をaccent-subtleの面とaccentの枠で示す。
  支援技術にはラジオボタンとして選択状態を渡す。
- キーボードで移ったフォーカスは輪郭を描かずに枠の色をaccentにする。ポインタで押した物には付けない。
  Tab・Shift+Tabで操作部品を順に巡り、Enter・Spaceで押せる。
- 状態はsemiboldのbodyの短い状態名と、mutedのbody-smの補足を縦に並べて示す。色だけで状態を伝えない。
- グループの中の一覧は種類ごとにmutedのbody-smをsemiboldにした小見出しでまとめ、種類同士を20px、項目同士を12px空ける。
  項目は名前（semiboldのbody）と操作のボタンを1行に置き、狭い窓ではボタンを次の行へ折り返す。
  その下に状態名と補足をmutedのbody-smの1つの文として続け、進み具合の帯・失敗・確認の面をその項目の下に置く。
  使えない操作のボタンも場所を残す。
- 1行の入力欄はボタンと同じ面・枠・角丸・余白とlabelの文字を使い、フォーカス中は枠をaccentにする。
  空のあいだはmutedの文字で何を入れるかを示し、Enterで隣の実行ボタンと同じことをする。
  入力欄と、それを使うボタンを1行に並べ、狭い窓では折り返す。
- 進み具合は高さ8px・6px角丸の帯で、地をborder、済んだ分をaccentで塗る。量と経過は帯の上の補足に文字でも書く。
- プログラムが書き出した行は、surface-raised・1px枠・6px角丸の面にmutedのbody-smで古い順に並べる。
  約8行を超える分は面の中で縦にスクロールし、最下部にいる間は新しい行に追従し、窓の幅が変わって行が折り返し直しても最下部に留まる。上へ戻して読んでいる間は、
  新しい行が来ても見ている行を動かさない。面の上のホイールは、面が動ける間は面だけを動かし、端に着いてから本文を動かす。
  端末の制御文字は除く。行が無いあいだは面を置かない。
- 失敗はdangerのbody-smで、原因と対象のパスを書く。操作に結び付く失敗はそのグループの操作の下に、
  設定ファイルの失敗は本文の先頭に出す。一覧の項目の失敗は対象と原因を短く書いて、
  アドレスや値などの詳細はログに書き、ログを開くボタンを失敗の文のすぐ下に置く。
- 自動でやり直す処理は待つ間も状態の補足に、次に試すまでの秒と何回目かを書く。止める操作は待つ間も使える。
- フォルダの選択などはOSの標準のダイアログを使い、窓の中に作らない。
- 取り消せない操作のボタンを押すと、そのグループの操作の下に確認の面（surface-raised・1px枠・6px角丸・12pxの余白）を開く。
  消える物と残る物を名前とパスで並べ、実行とやめるの2つのボタンを置く。
- テーマは自動・ライト・ダークを窓の中で選び、設定ファイルに保存して次の起動に残す。
  自動ではOSの明暗に従い、変わればその場で切り替える。
- 試験は二層とする。GPUIの試験用の窓（`crates/launcher/src/ui/tests.rs`）で表示・操作・保存と、
  最小の窓で余白の内に収まることを確かめる。実際の文字組みとレンダラーによる描画は
  `cargo run -p image-desk-launcher --example screenshot -- DIR` の画像で、明暗と最小の窓を見る。

## Verification

実装はSassの字下げ構文を使い、normalize.cssを先に読み込む。
変数の接頭辞は色が `--c-*`、余白が `--sp-1..5`、文字が `--fs-xs..xl`、角丸が `--radius-*` とする。
`designmd lint` は形式を検査する。表示の規則は二層の試験で確かめる。

- jsdom (`client/src/**/*.test.ts`) は、文字・状態・役割と名前・キー操作・保存した設定を確かめる。
- Chromium (`tests/page.rs`) は、エンジンでしか分からない位置・寸法・はみ出し・解決後の色を測る。
  1440×900・1280×720・375×812・320×640の明暗で、headerが上端に48pxの全幅で並び、
  アプリ名が左から12px、メニューボタンが右から12pxの36px四方にあり、ページが横にはみ出さないこと。
  同じ窓と768×1024で、描けた升も描けていない升もガチャの縦横比の同じ升で8px間隔に並び、
  1行に入るだけ並び、見出しが列の右端で終わること。広い窓では絵の列が入力の右に、
  狭い窓では下にあること。本番が絵の列の先頭で高さ128pxの横1行に並び、ページを広げないこと。
  上下のキーが見えている1行分動き帯へも移ること、拡大が窓に収まり下書きが等倍であること。
  TabとShift+Tabで送ったフォーカスがheaderの下に隠れないこと、押し続けたEnterが何も依頼しないこと。
  本番が窓の高さに収まり、768×1024の横長では条件が下に回ること、原寸では枠の中で送れて操作が見えること。
  狭い窓で回したガチャが見える位置に来ること。
  背景はSumiでrgb(25,25,25)、Kinariでrgb(250,246,239)となること。
  メニューがheader下端とボタン右端へ±1pxでそろい、テーマ設定のモーダルが中央に収まること。
  OSが暗色でもライトの明示指定が再読込後に残り、自動へ戻すとSumiになること。

画面を足したら、同じデータと画面サイズで変更前後を比べ、主要な画像の面積と見える件数を確認する。
新機能が動いても、重複情報や強い装飾で画像が隠れたら修正する。
