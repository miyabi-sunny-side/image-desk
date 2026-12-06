---
version: alpha
name: Sumi / image-desk
description: image-desk の画面の意匠。翡翠のアクセントを持つ Sumi と Kinari を使う。
colors:
  primary: "#167966"
  accent: "#167966"
  on-accent: "#ffffff"
  accent-subtle: "rgba(22, 121, 102, 0.10)"
  accent-text: "#0f5f50"
  surface: "#f7f6f2"
  surface-raised: "#ffffff"
  wash-base: "#efeee8"
  input: "#f7f6f2"
  on-surface: "#262b2d"
  muted: "#5e676c"
  border: "#dcdad2"
  border-subtle: "#e8e6df"
  border-strong: "#7f868a"
  scrim: "rgba(38, 43, 45, 0.4)"
  link: "#14506e"
  danger: "#b83227"
  danger-subtle: "#faeaea"
  warn: "#945800"
  hover-1: "rgba(38, 43, 45, 0.07)"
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
  rail:
    backgroundColor: "{colors.wash-base}"
    textColor: "{colors.muted}"
    typography: "{typography.caption}"
    width: 68px
  rail-current:
    backgroundColor: "{colors.accent-subtle}"
    rounded: "{rounded.md}"
  accent-text:
    backgroundColor: "{colors.surface-raised}"
    textColor: "{colors.accent-text}"
  bar:
    backgroundColor: "{colors.wash-base}"
    textColor: "{colors.on-surface}"
    height: 44px
  card:
    backgroundColor: "{colors.surface-raised}"
    textColor: "{colors.on-surface}"
    rounded: "{rounded.md}"
    padding: 12px
  hairline:
    backgroundColor: "{colors.border}"
    height: 1px
  hairline-subtle:
    backgroundColor: "{colors.border-subtle}"
    height: 1px
  button:
    backgroundColor: "{colors.surface-raised}"
    textColor: "{colors.on-surface}"
    typography: "{typography.label}"
    rounded: "{rounded.sm}"
    padding: 8px
  button-hover:
    backgroundColor: "{colors.hover-1}"
  button-primary:
    backgroundColor: "{colors.accent}"
    textColor: "{colors.on-accent}"
    typography: "{typography.label}"
    rounded: "{rounded.sm}"
    height: 44px
  button-danger-hover:
    backgroundColor: "{colors.danger-subtle}"
    textColor: "{colors.danger}"
  field:
    backgroundColor: "{colors.input}"
    textColor: "{colors.on-surface}"
    typography: "{typography.body}"
    rounded: "{rounded.sm}"
    padding: 8px
  field-edge:
    backgroundColor: "{colors.border-strong}"
    height: 1px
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

本書は意匠の規則だけを持つ。画面ごとの文言・項目の並び・寸法の細目は実装と試験が持ち、本書に写さない。
規則を変えるときは本書と `client/src/global.sass` を同時に変える。
テーマの保存キーは `image-desk:theme` とする。

## Colors

暗色はSumi、明色はKinariとする。Sumiから設計し、両方で検証する。
色は `client/src/global.sass` のCSS変数を使う。frontmatterはKinariの値を持つ。

| 役割 | Kinari | Sumi |
|---|---|---|
| surface | #f7f6f2 | #111416 |
| wash-base | #efeee8 | #161a1e |
| surface-raised | #ffffff | #1d2227 |
| input | #f7f6f2 | #12161a |
| on-surface | #262b2d | #e8eef2 |
| muted | #5e676c | #8d99a6 |
| border | #dcdad2 | #2c333b |
| border-subtle | #e8e6df | #22282f |
| border-strong | #7f868a | #66717d |
| accent / primary | #167966 | #2fb59b |
| on-accent | #ffffff | #091d19 |
| accent-subtle | rgba(22,121,102,.10) | rgba(47,181,155,.14) |
| accent-text | #0f5f50 | #67d9c2 |
| link | #14506e | #7fdbff |
| danger | #b83227 | #f06a6a |
| danger-subtle | #faeaea | #331b1d |
| warn | #945800 | #e5a93c |
| scrim | rgba(38,43,45,.4) | rgba(0,0,0,.6) |
| hover-1 | rgba(38,43,45,.07) | #272e35 |

- `primary` はlint用に `accent` と同値を持つ。製品の色名はaccentを使う。
- 面は3段とする。ページの地がsurface、レール・帯・入力パネルの地がwash-base、カードとボタンと
  モーダルがsurface-raisedである。入力欄の中はinputとし、カードの上で一段沈める。
- 背景・補助情報・通常操作は無彩色を基本とする。画像の周りに色の付いた面を置かない。
- accentは主操作の塗り・フォーカス・選択の印・処理中のスピナーに使う。塗りの上の文字はon-accent、
  面の上にaccentで書く文字とアイコンはaccent-text、選択の面はaccent-subtleとする。
  ホバーにはhover-1を使い、accent-subtleを流用しない。
- 塗りつぶす主操作は画面に最大1つとする。
- dangerは止める・消す操作と失敗に使う。塗らずに枠と文字で示し、ホバーの面だけdanger-subtleにする。
- 仕切りの線はborder、カードの中やまとまりの間の弱い線はborder-subtleとする。
  縁だけで周りと見分ける入力欄・選択欄の枠はborder-strongとし、面に対して3:1以上を保つ。
- 文字は両テーマで、置かれる面（ホバーと選択の面を含む）に対してWCAG 2.2 AAの4.5:1以上を保つ。
  色の意味は文字・形・アクセシビリティ属性でも示す。

### テーマの状態

`:root` をSumiの値と `color-scheme: dark` にする。
`data-theme="light"` でKinari、`data-theme="dark"` でSumiを明示指定する。
自動では属性と保存キーを削除し、OSの `prefers-color-scheme` に従う。
Kinariの明示指定とOS委任は同じSass mixinから出力し、`color-scheme: light` を設定する。
設定はlocalStorageへ保存し、初回描画前に適用する。`theme-color` はSumiのsurfaceとする。

## Typography

書体はsystem-uiとし、Webフォントを追加しない。サイズ・太さ・行高はfrontmatterの5役割を使う。
タイトルは1行で省略し、本文は16px以上とする。補助文は14px、ラベルは15px、注記は12pxを使う。
階層は色と太さで示し、独自サイズを増やさない。
数字は画面全体で等幅（`tabular-nums`）とし、本文の地で一度だけ指定する。

## Layout

### 内容と補助情報

生成した画像を最初の画面で見せる。現在地・選択・件数が既存の表示で分かるなら、説明帯を追加しない。
主要操作は対象の近くへまとめ、ヘルプ・確認・詳細説明は必要な操作から開く。
使う頻度の低い物（履歴・キー操作の一覧など）を開くボタンは帯に常設せず、設定の画面に置いてキーでも開く。
異常時の通知は必要だが、通常時に空の通知領域を予約しない。
使えない操作を並べて場所を取らない。その時に意味のある操作だけを出し、残りは1つのメニューにまとめる。

縦方向はページの通常スクロールを使う。mainに独立した縦スクロール領域を作らない。ただし広い窓の入力パネルは
窓の高さに収め、入力の領域だけを中でスクロールさせる。固定した帯（送るボタン、ダイアログの保存の行）の下に、
押せる物や読む物を潜らせない。帯は領域の外に自分の場所を取る。
中でスクロールする領域は、その向きに続きがある間だけ、上端・下端に1pxのborderの罫線と
12pxの薄い陰り（scrimの色を薄めた物）を出す。

### 画面の骨組み

- 幅1024px以上では窓の左端に幅68pxのレールを窓の高さいっぱいに固定する。地はwash-base、右に1pxの境界を持つ。
  上端にホームへ戻るアプリの印、その下に画面のリンクを用途のまとまりごとに置き、まとまりの間を1pxの罫線で分ける。
  下端にテーマと設定を置く。リンクは20pxのアイコンと12pxの短い語を縦に重ねた高さ44pxの升とし、
  正式な名前を `aria-label` と `title` に持つ。今いる画面は `aria-current="page"`、accent-subtleの面、
  accent-textの文字、レールの左辺のaccentの線で示す。件数はaccentの小さな札で升の角に出す。
- 1024px未満ではレールを出さず、上端に高さ48pxのstickyな帯を置く。左にメニューボタン、その右にアプリの印と名前を置く。
  メニューは左端から開く引き出しとし、scrimを敷いてページの上に重ねる。幅は最大280pxで、窓の右に48px以上を残す。
  項目はレールと同じまとまりと順で、正式な名前の行（高さ44px以上）にする。Esc・scrim・フォーカスが外へ出た時に閉じ、
  メニューボタンへフォーカスを戻す。開閉は `aria-expanded` に反映する。
- 机の画面（ガチャ・加工）は広い窓ではレールの右の上端に高さ44pxのstickyな帯を持ち、狭い窓では同じ並びをページの先頭に置く。
  左端に入力パネルを開閉するボタン（`aria-expanded`）、その隣に絵の表示を切り替えるタブ、右寄りに絵の大きさの切り替えを置く。
  右端は裏で進む処理と、解くまで続く状態（押すとその状態を変える画面へ行く静かなボタン）だけに使う。
  状態の表示は残りの幅に置き、収まらない時は末尾を省いて1行を保つ。折り返さず、何にも重ねない。
- 画面はそれぞれ自分のパスを持つ。再読み込みでは同じ画面に戻り、ブラウザの「戻る」で前の画面へ戻る。
  ブラウザの題は画面の名前とアプリ名を並べる。画面を移ったら、その画面の見出しか、前に操作していた所へフォーカスを置く。
  操作でフォーカスのある部品が消えたり使えなくなったりしたら、上にあるダイアログへ、無ければその画面のキーの止まる升
  （無ければ入力の欄、見出し）へ移し、bodyに落とさない。
- 机でない画面の本文の列は中央配置で最大720pxとする。左右の余白は12px、上下は狭幅16px・広幅24pxとする。
  絵を並べる画面（棚・アルバム）および3Dビューポートや3Dモデル管理を持つ画面（ポーズ・3Dモデル）は列を絞らず、レールの右の全幅を使う。
- 机でない画面は先頭に1行の帯を持つ。左に見出し、続けて絞り込みか画面の中の切り替え、右端にその画面の操作を置く。
  狭い窓では同じ順のまま折り返し、行の作りを混ぜない。
- 1つの画面が別々の物（型・流れ・実行履歴など）を持つ時は帯のタブで分け、1度に1つだけを出す。開いていたタブはブラウザに覚える。
- 画面の中身はまとまりごとにカードへ分ける。新しく作る欄と一覧は別のカードにし、見出しは16pxの太字とする。
- サーバーへの問い合わせ中は控えめな14pxの文字とスピナーを示す。失敗時はdanger色の短い説明と再試行を示す。
- ブレークポイントは768px、レールと入力パネルを横に並べるのは1024pxとする。幅320px以上でページを横にはみ出させない。
  余白は4/8/12/16/24pxを使う。通常ボタンの横14pxは部品固有の値とする。

### 机の画面

- 広い窓ではレールの右に幅368pxの入力パネル、その右の残り全部に絵の領域を置く。パネルは帯の下から窓の下端までとし、
  地はwash-base、右に1pxの境界を持つ。パネルを閉じると絵の領域がレールの右の全幅を使う。開閉はブラウザに覚える。
  閉じても書きかけの内容は保つ。条件を戻す・履歴から戻すなど入力へ書き込む操作は、パネルを開いてから行う。
- 狭い窓では入力、絵の順に縦へ並べる。
- 入力はまとまりごとのカードに分ける。たまにしか触らない欄（ネガティブ、送る文、詳細な条件）は既定で折りたたむ。
  折りたたんだ欄に内容がある時は、見出しの行に短い印で示す。
- 主操作のボタンはパネルの下端に固定し、1280×720の窓でスクロールせずに押せるようにする。
  書いた文の長さ・モデル・開いた欄でボタンを動かさない。
- 絵の領域はタブで選んだ1つの並びだけを出す。送った後は、その結果が出る並びへ切り替える。
- 分類から語を選ぶ面は広い窓では絵の領域の場所を全部使って開き、入力パネルは開いたままにする。
  閉じると絵の領域を元の表示のまま戻し、キーを開いた元へ返す。開いている間、帯のタブと大きさの切り替えは無効にする。
  狭い窓では下端に窓の高さの60%（最大560px）の面として開き、ページの末尾とキーで移った升を面の上まで送れるようにする。

## Elevation & Depth

階層は面の濃淡（surface・wash-base・surface-raised）と1pxの境界で示す。
影は重ねて開く面（引き出しのメニュー、モーダル、選び肢と候補の一覧）の `0 8px 32px rgba(0,0,0,.25)` だけに使う。
フォーカスは共通の `:focus-visible` に2pxのaccent色の輪郭と2pxの間隔を設ける。
枠で切れる所（レール、引き出し、タブ、スクロールする列の中）では輪郭を内側に描く。

## Shapes

角丸は操作部品6px、カードと絵の升とレールの升8px、モーダルと引き出し12px、札と比のピル9999pxとする。
同じ役割の部品で角丸を混ぜず、円形ボタンを作らない。

## Components

### アイコン

`client/src/lib/Icon.svelte` を辞書の正とする。絵文字や文字記号をアイコンの代わりに使わない。
SVGは24×24、currentColorの2px線、丸い端と角、通常は塗りなしとする。
サイズは1.2emで文字の基準線にそろえる。列挙には `ICON_NAMES` を使う。
アプリの印は `client/public/favicon.svg` を正とし、タブのアイコンとレール・帯の印に同じ物を使う。

### ナビゲーションとテーマ設定

画面の一覧は `client/src/lib/places.ts` の1か所に持ち、レールと引き出しのメニューが同じ順で使う。
テーマ設定は中央のモーダルで開く。自動・ライト・ダークの3つのラジオにmonitor/sun/moonのアイコンを使う。
選択は即時反映し、確認できるようモーダルを閉じない。閉じるボタン・Esc・scrimで閉じ、開いた元へフォーカスを戻す。

### 操作部品

- 通常ボタン（Secondary）はsurface-raised、1px枠、6px角丸、上下8px・左右14pxの余白とする。
  ホバーはhover-1、無効時は不透明度50%でポインターを付けない。
  絵の見出しや絵の上に置く小さな操作は高さ32px・14pxの小型にし、枠を保つ。
- 主ボタン（Primary）はaccentの面にon-accentの文字とする。机の送るボタンと入力欄に並ぶ物は高さ44px以上、
  机の送るボタンは列の全幅とする。画面の帯・選んだ絵の帯・ダイアログの下端では、隣のボタンと同じ高さにする。
  頼めない間は無効にし、足りない物をmutedの14pxでボタンのすぐ下に1文で書く。
  押した後の送信中はスピナーを添え、二度送らない。
- 一覧の行ごとに繰り返す主な操作は塗らず、accentの枠とaccent-textの文字で他の操作と分ける。
- 止める・消すボタンはdangerの枠と文字にし、塗らない。戻せない操作は確認のダイアログをキャンセルにフォーカスを置いて開く。
- 入力欄と複数行の入力欄はinputの面、border-strongの1px枠、6px角丸、16pxの文字、高さ44px以上とする。
  ラベルは上に置く。カードに1つだけの欄はラベルがカードの見出しを兼ね、複数の欄を持つカードは
  見出しを15px、欄のラベルをmutedの14pxにして階層を分ける。フォーカスでは枠をaccentにし、共通のリングも付ける。
  入力の誤りは枠をdangerにし、欄の下にdangerの14pxで直し方を書く。
  数の欄は単位と範囲を欄のラベルと検査で示し、説明文を常設しない。
- 選択欄はネイティブの `select` とし、入力欄と同じ面・枠・角丸・高さを使う。分類は `optgroup` で示す。
  選べない項目は消さずに無効にし、理由を短い語で項目名に添える。
- 少数から1つを選ぶ切り替え（タブ、絵の大きさ）は、1つの枠の中に選び肢を横に並べる。
  選んだ物はsurface-raisedの面・下辺2pxのaccentの線・太字で示し、役割（tab / radio）と矢印キーの移動を持たせる。
- 決まった値をすぐ入れる選び肢（縦横比など）は9999px角丸のピルにし、選んだ物はaccent-subtleの面・accentの枠・
  accent-textの文字と `aria-pressed` で示す。値の欄は残し、ピルに無い値も打てるようにする。
- 静かなアイコンボタンは透明背景の36px四方とする。名前は `aria-label` と `title` に持つ。
  枠付きの面の上で場所を示す必要がある時は通常ボタンと同じ枠を付ける。
  消す操作の物は、ホバーとフォーカスでdanger-subtleの面とdangerの色にする。
- 絵を選んでいる間は、画面の下端にsurface-raisedの面・border-strongの1px枠の帯を固定する。左に選んだ枚数、
  右に塗りの主操作を1つと通常ボタンを置き、残りは1つのメニューにまとめる。選ぶのをやめる操作は静かなアイコンボタンにする。
- カードはsurface-raisedの面、1px枠、8px角丸、12pxの余白とし、影を付けない。カードの中にカードを入れない。
- 折りたたみは `details` とし、見出しの行はmutedの14pxに向きの変わる小さな印を付ける。開くとon-surfaceにする。
  ControlNet（ポーズ・構図）のようにSDXL固有で任意に重ねる設定は折りたたみ区画に収め、設定済みのスロット数を見出しの札で示す。
- 推奨範囲を持つ連続値（denoise・ControlNet強度・終了位置など）は、0.05刻みの `input[type="range"]`、等幅の現在値表示、
  トラック背景の推奨範囲帯、推奨範囲外での `warn` 色＋「推奨外」表記、および3種前後のプリセットピルを組み合わせたガイド付きスライダーとする。
- 1つのボタンから開く選び肢はsurface-raisedの面・1px枠・12px角丸・影の一覧とし、矢印で移り、Escで閉じてボタンへ戻す。
  下に窓の余白が足りなければ上に開き、窓の端では内側へ寄せる。使えない選び肢は場所を残してmutedにし、理由を12pxで添える。
- 絵の升で開くメニュー（右クリック、メニューキー、Shift+F10）は、ボタンから開く選び肢と同じ面と行にする。
  ポインターの位置（キーでは升の中央）から右下へ開き、窓の右端・下端を越える時は左・上へ開く。
  どちらにも入らなければ窓の内側へ寄せ、高さは窓に合わせて中で送る。Shiftを押した右クリックはブラウザのメニューに任せる。
  その絵に今できる操作だけを罫線で分けた組に並べ、止める・消す選び肢はdangerの文字にし、同じ操作のキーを行の右にmutedで添える。
  選ぶ・Esc・外側の操作・ページのスクロール・窓の大きさの変更で閉じ、開いた升へフォーカスを戻す。升が消えた時は次の升か見出しへ移す。
- モーダルは中央配置、12px角丸、16px余白とscrimを使う。
  閉じるボタン・Esc・scrimで閉じ、内容は内部でスクロールできる最大80dvhとする。保存の行は中身のスクロールの外に置く。
  幅は操作だけのもの360px、絵を見せるもの760px、絵を大きく見せるものは最大1240px
  （いずれも左右に16pxずつ残す）とする。重なった時は一番上のものだけがキーを受ける。
  開いた時は印の付いた部品か最初の部品にフォーカスを置き、Tabは中で巡る。閉じたら開いた元へ戻す。
- 動きは150ms以下の位置・高さ・透明度の変化とスピナーに限る。
  `prefers-reduced-motion: reduce` では止める。

### 絵の並び

- 絵の升は固定の列幅にせず、領域の幅を列で分け合って埋める。大きさはS・M・Lから選び、ブラウザに覚える。
  大きさは升の幅の下限（128・192・272px）と升の間隔（8・12・12px）を決め、狭い領域でも1行にS 3つ・M 2つ・L 1つは並べる。
- 同じ縦横比の絵のまとまり（ガチャの候補）はその比の升を等しい幅の列に並べる。
  比の違う絵が混ざる並び（完成した絵）は、選んだ大きさを高さとする行に、絵ごとの比の幅で並べて折り返す。
  升より狭い領域では幅に合わせて縮め、比を保つ。
- 升はsurface-raisedの面・1px枠・8px角丸とし、絵は升いっぱいに置く。余白の帯を作らない。
- まだ描けていない升も同じ大きさで場所を持つ。描いている升にはスピナー、取り消した升と
  失敗した升には短い語を置き、失敗は理由を3行までdangerで添える。状態は升の名前にも書く。
- 升の角の札は状態をアイコンと短い語で示す。色だけにしない。絵の種類・アルバムの星・ラベルも角の小さな札で示す。
- ポインターを重ねた時だけ出す補助操作は、升の下辺に枠付きの小型ボタンで置く。同じ操作をキーでもでき、Tabの順には入れない。
- まとまりの見出しは1行に省略した本文と、mutedの14pxの条件・時刻・進み具合を並べる。操作は右に置き、
  進んでいる間は止める操作、終わった後は「その他の操作」のメニューを同じ場所に出す。まとまりの間は1pxの罫線で分ける。
- 空の一覧には、何の一覧が空なのかと、どうすれば並ぶのかを1文で書く。
- 透明な所のある絵は絵の範囲にだけwash-baseとborderの2色の16pxの市松を敷く。
- 拡大表示は窓の高さに収め、ダイアログに縦のスクロールを出さない。操作が折り返しても絵の全体を送らずに見せる。
  原寸の切り替えでは枠の中で縦横に送り、操作は見える範囲に残す。

### 一覧と状態

- 行の一覧は罫線で区切り、行の左に名前と補助の情報、右に操作を常に同じ場所に置く。
  行に常設する操作は変える・消すの静かなアイコンボタンまでとする。状態で入れ替わる操作（止める・再開など）は
  同じ場所に、その時できる1つだけを出す。使えない操作を無効のまま並べない。
- 今の状態はmutedのラベルと値の2列の一覧（14px）で示す。
  無いことが正常な物は、警告の色を使わずに状態として示す。失敗だけをdangerで示し、理由と次にできる操作を並べる。
- 進み具合は高さ8px・6px角丸の帯で、地をborder、済んだ分をaccentで塗る。段階と量は帯の上に文字でも書く。
- 知らせ（待機列の停止など）はaccentの1px枠とaccent-subtleの面に、誰が・理由・いつまでと、解く操作を置く。

### 候補の一覧

- 入力に合わせて開く候補（プロンプトの補完、語やラベルを探す欄）は、surface-raisedの面・1px枠・6px角丸・影の一覧とする。
  カーソルのある行の下に開き、窓の端では内側に寄せ、下に入らなければ上に開く。高さは窓に合わせて中で送る。
- 候補は高さ44px以上とし、名前は省かず折り返す。選んでいる候補はhover-1の面と左の2pxのaccentの線で示し、
  `aria-activedescendant` で伝える。選んでいる行の補助の文字はon-surfaceにする。
- 打った文を正とし、候補が無ければ開かない。IMEの変換中のキーはIMEに任せる。Escは一覧だけを閉じる。
  置き換えはブラウザの「元に戻す」で戻せるようにする。

### 語を選ぶ面

- 分類から語を選ぶ面はモーダルにせず、[机の画面](#机の画面)の規則で絵の領域の場所に開く。
- 面は見出しの行、絞り込みの行、区分の列と語の列とする。広い窓では語を幅260px以上の列に並べ、
  1語を細い列で何行にも折らない。今の分類と区分はhover-1の面とaccentの左の線で示す。
- 語の行は高さ44px以上とする。欄に入っている語はチェックと `aria-pressed` で示し、色だけにしない。
- 辞典が無い時は、面の中にmutedの1文で設定へのリンクと一緒に示し、警告にしない。

### キー操作

- 一覧は升を1つだけTabの順に入れ、h・j・k・lと矢印で升を移る。上下は見えている並びの1行分動き、
  端からは次の並びへ続ける。Enter・Spaceで拡大する。閉じたら最後に見ていた升へフォーカスを戻す。
- 入力欄の中のキーは入力に任せ、Ctrl（Command）+Enterで送り、Escで一覧へ戻る。
  IMEの変換中、Alt・Ctrl・Commandを伴うキーは奪わない。
  ただしCtrl+Kは、候補や履歴の一覧を移る所の外でも何もせずに受け、ブラウザの検索へ渡さない（Caps Lockの間も同じ）。
- 押し続けたEnterはボタンを押し直さず、フォームを送り直さない。
  何度も起きては困るキーの操作もキーリピートでは起こさない。
- フォーカスやページ内の移動で見せる部品は、上端の帯の下に隠さない。
- `?` でキー操作の一覧を、Ctrl+Rでプロンプト履歴を開く。どちらも設定の画面のボタンからも開ける。
  キーの一覧の内容は実装の表から作り、本書には書かない。

## Verification

実装はSassの字下げ構文を使い、normalize.cssを先に読み込む。
変数の接頭辞は色が `--c-*`、余白が `--sp-1..5`、文字が `--fs-xs..xl`、角丸が `--radius-*` とする。
`designmd lint` は形式を検査する。表示の規則は二層の試験で確かめる。

- Vitest (`client/src/**/*.test.ts`, happy-dom) は、文字・状態・役割と名前・キー操作・保存した設定を確かめる。
- Chromium (`tests/page.rs`) は、エンジンでしか分からない位置・寸法・はみ出し・解決後の色を、
  1440×900・1280×720・768×1024・375×812・320×640の明暗で測る。何を測るかは各試験の題が持つ。

見た目を変えたら、同じデータと画面サイズで変更前後を比べ、主要な画像の面積と見える件数を確認する。
新機能が動いても、重複情報や強い装飾で画像が隠れたら修正する。
