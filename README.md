# image-desk

A small web server for drawing still pictures in quick rounds, picking the good ones and
finishing them. It is one executable for Linux and Windows that serves its own page, keeps its
work in an SQLite database, and drives a [ComfyUI](https://github.com/comfyanonymous/ComfyUI)
API for the pictures.

The server offers the models of its [catalog](#models) and tells which of them the ComfyUI it is
set to has installed. From its [page](#the-page) or its [HTTP API](#http-api) it draws a gacha
(many quick drafts of one prompt, each of its own seed), keeps the drafts as small WebP
pictures, and draws the finished PNG of a chosen draft. For writing prompts it keeps a
[tag dictionary](#tag-dictionary) of Danbooru's tags, fetched when asked, which finds tags by
romaji, kana, kanji or English.

On Windows, the [launcher](#launcher) comes with the server: a window that installs ComfyUI
with everything it runs in and the models, starts and stops ComfyUI and the server, and opens
the page in the browser.

## Install

Download the archive for your system and its `.sha256` file from the
[Releases](https://github.com/miyabi-sunny-side/image-desk/releases) page.

| System | Archive | Executable inside |
| --- | --- | --- |
| Linux x86-64 | `image-desk-linux-x86_64.tar.gz` | `image-desk` |
| Windows x86-64 | `image-desk-windows-x86_64.zip` | `image-desk.exe`, `image-desk-launcher.exe` |

On Linux, check the download and unpack it.

```sh
sha256sum -c image-desk-linux-x86_64.tar.gz.sha256
tar -xzf image-desk-linux-x86_64.tar.gz
```

On Windows (PowerShell), compare the printed hash with the one in the `.sha256` file, then
unpack the archive.

```powershell
Get-FileHash image-desk-windows-x86_64.zip -Algorithm SHA256
Expand-Archive image-desk-windows-x86_64.zip -DestinationPath image-desk
```

## Run

On Windows, open `image-desk-launcher.exe` from the unpacked folder instead: it installs
ComfyUI and the models and starts the server (see its [first start](#launcher)). The rest of
this section runs the server by hand.

```sh
./image-desk
```

Then open <http://127.0.0.1:5020>. `GET /healthz` answers `ok`, `GET /api/info` answers the
version and the [switches](#environment) of the running server as JSON, with whether an
[LLM](#converting-prompts) is set (`llm`), and `GET /api/models`
answers the [models](#models) with whether each can be drawn with. Stop the server with
<kbd>Ctrl</kbd>+<kbd>C</kbd>. The server listens on all IPv4 interfaces of the machine, unless
`HOST` names one.

```text
usage: image-desk [--config FILE] [--state DIR]
       image-desk --version | --help
```

## The page

On the left is the form; on the right, a strip of the finished pictures and below it the
gachas, newest first (on a narrow screen they follow one another). Choose a model, which sets
the size it recommends, write the prompt and press 回す. The candidates appear 128px wide, in
the shape of the size drawn, and fill in as each is drawn. Open one to see its draft at full
size with the settings and seed it was drawn with, and ask for its finished picture (本番出力).
A candidate whose finished picture was asked for shows where it stands. A finished picture
opens fitted to the window or at its own size, and 保存 downloads the PNG.
What uses a finished picture (handing it on to an edit, drawing a part of it again, making it
twice as large (2倍化) or cutting its background out (背景を切り抜く) by a
[tool](#upscales-and-cutouts), adding it to a character) is gathered
under 使う in its viewer, and in the bar of the pictures chosen on the shelf; its choices open
below it and are gone through with the arrows, a tool that cannot be run shown with why, and
<kbd>Esc</kbd> closes them. What a tool made waits on the shelf as an edit does, named by what was
done; its viewer tells the work, the tool and the picture it was made from, which opens on a
press. Where a picture is transparent, a check shows through.

An edit kept under a name is a [template](#templates-and-flows) (型として保存, beside the count of
the edit, or on the screen 型と流れ, from the menu, at `/templates`), of a model with its
instruction, its references and its count, or of a tool; templates in their order make a flow.
Both are kept, changed and removed on that screen, a template a flow takes refused with the flow
named. 型・流れを当てる… under 使う applies a template to a picture, or runs a flow from it, each
step making one picture; the screen follows each run step by step, with the pictures made (each
opened in its viewer, one deleted from the shelf since told so), where it stopped and why and the
steps never asked for, cancels one still going, and lets the record of one that ended go, its
pictures staying on the shelf. The edits may be asked of other models at once
(ほかのモデルにも頼む), as many pictures taken as the model that takes fewest, each cell named
with the model it was made with, and with an LLM
in the settings an instruction is turned into English for the models (英語の指示に).

A picture is put in the [album](#album) or taken out of it by <kbd>s</kbd> on its cell or in its
viewer, or by the star of its viewer, and the pictures in it are marked with a star on the
shelf; one that bears labels is taken out once the labels that go with it are told and it is
asked again. Labels are put on the pictures chosen on the shelf (ラベル…, or <kbd>Shift</kbd>+<kbd>L</kbd>),
on one picture from its viewer, or on those chosen in the album: the labels there are offered as
a name is typed, the one of that very name (else the first) chosen for Enter, and a label is made
only from 新しく作る. A picture's viewer shows the labels it bears, each taken off there, and
the button to put one on, also when it bears none. Each picture tells by itself whether it is in the album and its labels, so
the page reads nothing more of the album to mark them. The album has a screen of its own (アルバム,
from the menu, at `/album`), narrowed by every label chosen and by kind, where pictures are
chosen to put labels on or to take out, and the labels are renamed and let go of; a viewer opened
there goes through the album's pictures as narrowed. Choosing the
pictures of a character or an edit from the shelf, the album may be chosen from instead, by its
labels.

While pictures wait in the [inbox](#inbox), the header tells how many wherever the page is (and
leads there), and so does the menu. Its screen (受信箱, at `/inbox`) shows each with who sent it, what they ask,
where it came from, its size and when it came; a picture is taken onto the shelf (into the album,
as it is unless told otherwise, with labels offered as the labels of the album are, and as the
next picture of the edit when asked) or thrown away.

While the queue is [held](#holding-the-queue), the header says so wherever the page is (and leads
to the settings), and the desks, the shelf and the templates tell who holds it, why and until when, each hold lifted there; the settings
hold it from the page, with why and for how long.

Each gacha can be cancelled, deleted (its finished pictures stay), or put back into the form to
draw again. The page follows the server, so what it shows stays as it is after a reload.

As you type a prompt, the item at the caret (after the last comma or line break) is looked up
in the tag dictionary and among your prompt sets, by romaji, kana or English, and the
candidates open under the caret's line, none of them chosen. Tab puts in the one chosen, or the
first; Enter puts in the one chosen, and is a line break while none is. A candidate put in takes
the place of what you typed, with a comma to go on from; a set puts in its whole prompt, and the
browser's undo takes either back. Moving the caret, pasting and undoing open no candidates.
Below the prompts, a box of a fixed height shows the text the chosen model is sent, the items
read as tags underlined, and tells when the model reads no weights; its button shows the whole.

For the words you do not remember, the book button beside a prompt's label (or
<kbd>Ctrl</kbd>+<kbd>/</kbd>, or <kbd>t</kbd> from the gachas) opens the tags by their categories
and slots, beside the form: at the right of a wide window, the pictures in fewer columns left of
them, and at the bottom of a narrow one. They open where they were last.
A word chosen goes into the prompt used last at its caret, a word already there is checked, and
choosing it again takes it out. The words can be narrowed within the slot or looked for in the
whole dictionary, each opens its override, and a word of your own can be made there.

The bookmark button beside a prompt's label (or <kbd>Ctrl</kbd>+<kbd>S</kbd> in it) keeps what is
chosen in the prompt, or the whole of it, as a prompt set with a label and a reading; the
candidates offer it at once. The sets are listed, changed and removed on their own screen
(プロンプトセット, from the menu, at `/sets`), where a label another set has is refused.

The LoRA screen (LoRA, from the menu, at `/loras`) installs a LoRA from the address or the
number of a model of Civitai or Civitai.red and lists each with its preview, family, strength,
trained words and where its fetch is, which goes on in the background and is told in the header
wherever the page is; a fetch can be stopped and taken up again, and a LoRA changed (its name,
strength, trained words and family) or removed with its file. The key of Civitai, for the LoRAs
only a signed-in user can download, is kept and let go in the settings, which tell only whether
one is kept. In the prompt, the candidates and the tags by their categories (LoRA, at the head
of the slots) offer the LoRAs of the family of the model chosen; one chosen goes in with its
trained words, and chosen again in the panel goes out with them while they follow it as they
came. The keys of the weight step the strength of the LoRA at the caret, the box of the text
sent tells each LoRA with its strength or why it cannot be drawn with, and a refusal of the
server for a LoRA is told under the prompt.

The shelf beside the form holds every finished picture: those of the gachas, those of the edits
and those brought, each marked by its kind, narrowed to one kind when asked, and listed whole on
its own screen (棚, from the menu, at `/shelf`). Pictures are brought onto it by a file chosen
(取り込む), dropped on the page or pasted, and what is refused is told with why. The tabs at the
head of the form switch between the gachas and the edits (`/edit`): an edit takes a model that
edits pictures, the pictures of the shelf in the order its instruction counts them
(`<Picture 1>`, ...), the instruction, written as a prompt is, how many and the seed. A picture
is handed on to an edit from its viewer (渡す, then 加工へ渡す, or <kbd>a</kbd> there), by <kbd>a</kbd> on its cell, or chosen from
the shelf in the edit; what an edit makes goes onto the shelf, and can be handed on to the next.
The menu leads to both desks as well, and <kbd>g</kbd> and <kbd>e</kbd> go to them; the button that
asks for an edit waits for its instruction, and says so. A picture deleted from the shelf leaves
the edit too. Files dragged over the page are shown where they go.
With an LLM in the settings, the prompt can be converted into words or tags (文章に, タグに), and
the browser's undo takes it back.

A character keeps the pictures that show one person with the prompts that draw them (キャラクター,
from the menu, at `/characters`). On the shelf's own screen, 選ぶ (or <kbd>x</kbd> on a cell) starts
choosing: a press chooses a drawn picture or lets it go, the order chosen is numbered, and the
pictures chosen make a new character (キャラクターにする) or are added after those of one there is
(キャラクターへ足す), as one picture is from its viewer. In a character, the pictures are put in the
order they are used, each with its role (the front, the whole body, a face), turned round and
taken off by their buttons or by <kbd>Shift</kbd> with an arrow and <kbd>Delete</kbd> on a
picture; its prompt of tags and its description are written with the candidates as a prompt is,
and may name LoRAs. A name another character has, told apart neither by case nor by spaces and
`_`, is refused. The candidates of a prompt offer the characters by name and reading, marked
[キャラ], and one chosen writes what the family of the model chosen reads. In an edit,
キャラクターから入れる puts a character's pictures after the pictures, from the first, as many as
the model takes, telling how many do not go in. A picture a character holds is not deleted from
the shelf, and its viewer tells which characters hold it.

A part of a picture of the shelf is drawn again by painting a mask over it (一部を描き直す, from
its viewer or the edit): a brush and an eraser of any width, by mouse, touch or pen, each hand
undone and done again, and all cleared. The mask is sent at the picture's own size, its edges
blurred inward by a width of the picture's shorter side (1.5% unless changed), with what is drawn
there, a model of SDXL, how strongly and how many. The button that asks waits for something painted, not the whole, and for what is drawn
there, saying which is missing; the picture is seen whole with it in any window, the other terms
folded below it. The mask stays, to ask again on other terms;
the viewer of a picture drawn again shows the original in its place on asking. Without the
nodes an inpaint needs, the dialog tells what to bring.

<kbd>Ctrl</kbd>+<kbd>R</kbd> (<kbd>Control</kbd>+<kbd>R</kbd> on macOS), wherever the keys are,
or プロンプト履歴 in the menu, opens the history of the prompts in place of reloading the page.
Every word typed narrows it, the last used first, each with its picture, model, size, when it
was used last and how many times. <kbd>Enter</kbd> brings the prompts of the one chosen back
into the form, <kbd>Shift</kbd>+<kbd>Enter</kbd> its model, size and count too, and the
browser's undo takes each field back to what it held. An entry can be removed from it.

The settings (設定, from the menu, at `/settings`) fetch, update or remove the
[tag dictionary](#tag-dictionary) and show its progress, which the header also tells while a
fetch runs, wherever the page is. Below, you find a tag as you type and keep your own Japanese
name, reading and slot for it, shown beside the dictionary's; leaving a field empty gives it back
to the dictionary. The page works the same without a dictionary.

| Key | What it does |
| --- | --- |
| <kbd>h</kbd> <kbd>j</kbd> <kbd>k</kbd> <kbd>l</kbd>, arrows | Move among the candidates and the finished pictures; in an open one, go to the one before or after |
| <kbd>Enter</kbd> | Open the candidate |
| <kbd>f</kbd> | Ask for the finished picture, or open it once it is drawn |
| <kbd>i</kbd> | Go to the prompt |
| <kbd>Ctrl</kbd>+<kbd>Enter</kbd> | Draw, from the form |
| <kbd>↓</kbd>, <kbd>Ctrl</kbd>+<kbd>↓</kbd> or <kbd>Ctrl</kbd>+<kbd>J</kbd> | While candidates are open: go into them, then down (<kbd>Control</kbd> on macOS) |
| <kbd>↑</kbd>, <kbd>Ctrl</kbd>+<kbd>↑</kbd> or <kbd>Ctrl</kbd>+<kbd>K</kbd> | While one is chosen: up, from the first back to none chosen |
| <kbd>Tab</kbd> / <kbd>Enter</kbd> | Put in the candidate chosen; Tab takes the first while none is, Enter is a line break |
| <kbd>Esc</kbd> | Close the candidates |
| <kbd>Ctrl</kbd>+<kbd>↑</kbd> <kbd>↓</kbd> (<kbd>⌥</kbd><kbd>⌘</kbd>+<kbd>↑</kbd> <kbd>↓</kbd> on macOS) | With no candidates open, raise or lower the weight of the item at the caret by 0.1 |
| <kbd>Ctrl</kbd>+<kbd>/</kbd>, or <kbd>t</kbd> from the gachas | Open the tags by their categories; while they are open, go into them from outside, or close them from inside |
| <kbd>Alt</kbd>+<kbd>S</kbd> (<kbd>⌥</kbd>+<kbd>S</kbd> on macOS) | In them: narrow within the slot or the whole dictionary |
| <kbd>j</kbd> <kbd>k</kbd> (<kbd>↓</kbd> <kbd>↑</kbd>), <kbd>l</kbd> <kbd>h</kbd> (<kbd>→</kbd> <kbd>←</kbd>) | In them: move among the slots or the words, into the words and back |
| <kbd>Enter</kbd> or <kbd>Space</kbd>, <kbd>e</kbd>, <kbd>/</kbd>, <kbd>Esc</kbd> | In them: put a word in or take it out, open its override, go to the filter, close them |
| <kbd>g</kbd>, <kbd>e</kbd> | Go to the gachas, or to the edits, from any screen (but from a field or a dialog) |
| <kbd>a</kbd> | On a picture of the shelf, or in its viewer: hand it on to the edit (the other uses are under 使う) |
| <kbd>↑</kbd> <kbd>↓</kbd> (or <kbd>j</kbd> <kbd>k</kbd>) | Choosing a template or a flow to apply: go through them |
| <kbd>s</kbd>, <kbd>Shift</kbd>+<kbd>L</kbd> | On a picture of the shelf or the album, or in its viewer: put it in the album or take it out; put labels on it (on those chosen, while choosing) |
| <kbd>Shift</kbd>+<kbd>←</kbd> <kbd>→</kbd> (or <kbd>H</kbd> <kbd>L</kbd>), <kbd>Delete</kbd>, <kbd>Enter</kbd> | On a picture of the edit: move it one before or after, take it off, name it in the instruction |
| <kbd>x</kbd>, <kbd>Esc</kbd> | On the shelf's own screen: choose a picture or let it go, stop choosing |
| <kbd>Shift</kbd>+<kbd>↑</kbd> <kbd>↓</kbd> (or <kbd>K</kbd> <kbd>J</kbd>), <kbd>Delete</kbd> | On a picture of a character or a step of a flow: move it one before or after, take it off |
| <kbd>[</kbd> <kbd>]</kbd>, <kbd>e</kbd>, <kbd>v</kbd>, <kbd>Ctrl</kbd>+<kbd>Z</kbd> (with <kbd>Shift</kbd>, or <kbd>Ctrl</kbd>+<kbd>Y</kbd>), <kbd>Ctrl</kbd>+<kbd>Enter</kbd> | Painting a mask: a thinner or thicker brush, the eraser, the paint hidden, a hand undone or done again, ask |
| <kbd>Ctrl</kbd>+<kbd>S</kbd> | Keep what is chosen in a prompt, or the whole of it (from outside the prompts, the one used last), as a prompt set |
| <kbd>Ctrl</kbd>+<kbd>R</kbd> | Open the history of the prompts, from anywhere |
| <kbd>↑</kbd> <kbd>↓</kbd>, <kbd>Ctrl</kbd>+<kbd>J</kbd> <kbd>K</kbd>, <kbd>Enter</kbd>, <kbd>Shift</kbd>+<kbd>Enter</kbd>, <kbd>Ctrl</kbd>+<kbd>D</kbd> (<kbd>⌘</kbd>+<kbd>D</kbd> on macOS) | In the history: move, bring the prompts back, bring them back with the model and size, remove one |
| <kbd>Esc</kbd> | Close, or leave the form for the candidates |
| <kbd>?</kbd> | List the keys |

### Files

The server needs no settings to start. It reads its settings file and keeps its state in the
places of the user's system, unless the command line names others.

| | Linux | Windows | Option |
| --- | --- | --- | --- |
| Settings file | `$XDG_CONFIG_HOME/image-desk/config.yaml` (default `~/.config/image-desk/config.yaml`) | `%APPDATA%\image-desk\config.yaml` | `--config FILE` |
| State directory | `$XDG_STATE_HOME/image-desk` (default `~/.local/state/image-desk`) | `%LOCALAPPDATA%\image-desk` | `--state DIR` |

- The settings file is YAML. Every setting has a default, so a missing file at the default place,
  an empty file or one with only comments is valid. A file named with `--config` must exist.
  Settings the server does not know stop the start with the file and the setting named. The
  [launcher](#launcher) writes `comfyui`, `catalogs` and `comfyui_models` into the file at the
  default place and keeps the other settings.

  | Setting | Default | Meaning |
  | --- | --- | --- |
  | `comfyui` | `http://127.0.0.1:8188` | The ComfyUI API the server draws with and asks for its model files. |
  | `catalogs` | none | More model catalogs, offered after the built-in one: file paths (relative to the folder of the settings file) or `https://` addresses (`http://` only to this machine: `127.0.0.1`, `[::1]` or `localhost`). |
  | `manage_models` | `true` | Whether the server asks ComfyUI to unload its models (`POST /free`) before it draws with a model of another family. Set it to `false` when a proxy in front of ComfyUI unloads models itself. |
  | `comfyui_models` | none | The `models` folder of the ComfyUI the server draws with (a path relative to the folder of the settings file, or an absolute one), into whose `loras/image-desk/<desk>/` [LoRAs](#loras) are installed. Without it no LoRA is installed; everything else works. |
  | `llm` | none | An LLM of an API like OpenAI's that [converts prompts](#converting-prompts) when asked: `url` (the base of its API, which `/chat/completions` follows, such as `http://127.0.0.1:8000/v1`), and as needed `model`, `api_key` (sent as a bearer token, and told nowhere else) and `timeout` (seconds, 120 when not told). Without it, nothing is converted; everything else works. |
  | `tag_sources` | none | A file of the form of [`tags.yaml`](tags.yaml) (a path relative to the folder of the settings file) that pins the sources of the [tag dictionary](#tag-dictionary) instead of the built-in one, for example to fetch them from a mirror. |
  | `hosts` | none | More names the server is opened by, such as `desk.example.ts.net` (letters, digits, `.`, `-` and `_`), beside those it always answers: see [Names it answers](#names-it-answers). |

  ```yaml
  comfyui: http://127.0.0.1:8188
  catalogs:
    - my-models.yaml
  manage_models: true
  comfyui_models: /home/me/ComfyUI/models
  ```

- The state directory holds the database `image-desk.sqlite3` (SQLite in WAL mode) and the
  folder `pictures`, with each draft as `<id>.webp` and each finished picture as `<id>.png`, and
  the folder `inbox` with the pictures handed in to the [inbox](#inbox) likewise. It is made on
  the first start. A database written by a newer version of image-desk is refused
  instead of being changed. Once it is fetched, the [tag dictionary](#tag-dictionary) is kept
  there as `tags.sqlite3`, fetched by way of `tags-fetch/`. The [LoRAs](#loras) and the key of
  Civitai are kept in the database; the files of the LoRAs are in the models folder of ComfyUI. On Windows the state directory is the
  same folder as the default install folder of the [launcher](#launcher); none of the names the
  launcher puts there is one of these.

### Environment

| Variable | Default | Meaning |
| --- | --- | --- |
| `HOST` | `0.0.0.0` | The IP address to listen on, such as `127.0.0.1` for this machine alone. Any other value stops the start. |
| `PORT` | `5020` | HTTP port, a decimal number from 1 to 65535. Any other value stops the start. |
| `LOG_LEVEL` | `info` | `off`, `error`, `warn`, `info`, `debug` or `trace`. Other values mean `info`. |
| `IMAGE_DESK_RESTRICTED_CATEGORIES` | off | Whether the tags of the [restricted categories](#restricted-categories) of the tag dictionary are shown. Set it explicitly where the server runs. |

`IMAGE_DESK_RESTRICTED_CATEGORIES` takes `on`, `true` or `1`, and `off`, `false` or `0`. Any
other value, an empty one included, stops the start with the variable named.

### Names it answers

The server has no login, so it checks where each request comes from instead:

- It answers a request to an IP address (`127.0.0.1`, `192.168.1.10`, `[::1]`), to `localhost`,
  to the name of the machine it runs on and that name with `.local` (`agent-hub`,
  `agent-hub.local`), and to the names the setting `hosts` adds; the port is not looked at. A
  request to any other name, such as one that points at the machine only for a while (DNS
  rebinding), is refused with 403 and a reason that names the setting to add it to, and the
  log tells each name refused once. A request without a `Host` is refused with 400.
  `GET /healthz` answers whatever the name.
- A request that changes something (any but `GET`, `HEAD` and `OPTIONS`) is refused with 403
  when it comes from a page of another site: its `Origin` names another host or port than the
  one it is sent to, or the browser tells it is cross-site (`Sec-Fetch-Site`). A request
  without an `Origin`, as programs and other servers send them, goes through.
- A picture brought (`POST /api/imports`) is to be told to be one (`Content-Type: image/…`),
  which no form of another page can send; else 415.
- No answer is shown in a frame of another page (`X-Frame-Options: DENY` and
  `Content-Security-Policy: frame-ancestors 'none'`).

## HTTP API

All routes are under `/api` and answer JSON, except the pictures. An error is answered as
`{"error": "..."}` with status 400 (the request cannot be drawn), 404 (no such item) or 409
(the item is not in a state that allows it). A request refused for what it holds names the field
first, in the query or in the body alike (`note: it is missing`, `from: there is no such field
(the fields are sender, note, source, name)`, `count: 0 is not from 1 to 16`).

| Method and path | What it does |
| --- | --- |
| `GET /api/models` | The models of the catalogs, with whether each can be drawn with, and how many pictures an edit by it takes at most (`pictures`, 0 for a model that draws gachas); whether ComfyUI has the nodes an [inpaint](#inpaints) is drawn with (`inpaint`); and the [tools](#upscales-and-cutouts) (`tools`), each with its `id`, `kind`, what it `does` (`upscale` or `cutout`), its `name`, the files ComfyUI lacks of it (`missing`), whether it has its `nodes`, and so whether it can be run (`available`). |
| `POST /api/gachas` | Draws a gacha: `{"model", "positive", "negative"?, "width"?, "height"?, "count", "seed"?}`. Answers 201 with the gacha and its waiting candidates. Its `recipe` keeps the prompts as written (`positive`, `negative`), as the model is sent them (`sent`), as [Prompts](#prompts) tells, and the [LoRAs](#loras) the prompts name (`loras`: `name`, `file`, `strength`). Answers 400 with the reason when a LoRA cannot be drawn with, or the model edits pictures. |
| `GET /api/history?q=&kind=&offset=&limit=` | The [history](#history) of the prompts: the entries that hold every word of `q`, of one `kind` (`gacha` or `edit`) when it is told, the last used first (default 30, at most 200). Each has its `kind`, its `positive` and `negative` prompts, the `model`, `width`, `height`, `count` and first `seed` it was used with last, how many `uses`, `first_used` and `last_used`, its last `gacha` or `edit` while it is there, the pictures an edit was made from last (`inputs`), and a `picture` (`{"kind", "id", "url"}` or `null`). |
| `DELETE /api/history/{id}` | Removes an entry of the history. |
| `GET /api/sets` | The [prompt sets](#prompt-sets), the last changed first: `id`, `label`, `reading`, `body`, `created`, `updated`. |
| `POST /api/sets` | Keeps a prompt set: `{"label", "reading"?, "body"}`. Answers 201, or 409 when another set has the label. |
| `PUT /api/sets/{id}` | Changes a prompt set, as `POST` keeps one. |
| `DELETE /api/sets/{id}` | Removes a prompt set. |
| `POST /api/prompts/convert` | Converts a prompt by the [LLM](#converting-prompts): `{"text", "to"}`, `to` being `words` (tags into a paragraph), `tags` (words into tags) or `instruction` (an instruction of an [edit](#edits), in any language, into English). Answers the `text` converted, `to` and how long it took (`elapsed`, in milliseconds); 409 when no LLM is set or another prompt is being converted, 400 when the prompt holds nothing to convert, and 502, with why, when the LLM cannot be reached, does not answer in time or answers no prompt. The prompt given is not changed. |
| `POST /api/prompts/preview` | How prompts are read and what a model is sent: `{"model", "positive", "negative"?}`. Answers the `family`, whether it reads `weights`, and for each prompt its `items` (`kind` `tag`, `text` or `lora`, what was written as `text`, the tag's or the LoRA's `name`, the tag's `type`, the `weight`, whether a line `break` follows, for text that is an alias of a tag the tag it is an alias of (`alias_of`), and for a LoRA the `strength` it is drawn at and, when it cannot be drawn with, the `problem`: `missing`, `not_ready`, `undecided`, `other_family` or `strength`), the text `sent`, and whether weights are left out (`weights_left_out`). Quick enough to call at each key. |
| `GET /api/gachas?before=&limit=` | The gachas, newest first, each with its candidates (default 20, at most 100). |
| `GET /api/gachas/{id}` | One gacha with its candidates. Each candidate tells the finished picture last asked for from it (`final`: `{"id", "state"}` or `null`). |
| `POST /api/gachas/{id}/cancel` | Cancels the candidates of the gacha that are still to be drawn. |
| `DELETE /api/gachas/{id}` | Deletes the gacha, its candidates and their pictures. Finished pictures made from it stay. |
| `GET /api/candidates/{id}/picture` | The draft of a drawn candidate, as WebP. |
| `POST /api/finals` | Draws the finished picture of a drawn candidate: `{"candidate": id}`. Answers 201, or 200 with the finished picture asked for before while that is waiting, being drawn or drawn. |
| `GET /api/finals?before=&limit=&kind=` | The finished pictures of the shelf, newest first, of one `kind` when it is told: `gacha`, `edit` or `import`. Each has its `id`, `kind`, `state`, `width` and `height`, and its `recipe` (the edit's has its `inputs`, and the work of a tool its `tool`), or, for a picture brought, its `name` and no recipe; whether it is in the [album](#album) (`album`), since when (`added`, Unix time in milliseconds, `null` when it is not), the labels on it by their names (`labels`, each `id` and `name`), and where it is fetched whole (`picture`) and small (`small`). Every answer that tells a finished picture (the shelf, an edit, the album, a picture brought or taken in from the inbox) tells it so, in the one reading of its list. |
| `GET /api/finals/{id}` | One finished picture. |
| `POST /api/finals/{id}/cancel` | Cancels the finished picture if it is still to be drawn. |
| `DELETE /api/finals/{id}` | Deletes the finished picture and its PNG. Answers 409 while anything keeps it, telling everything that does at once, each with how to let it go (`picture 5 cannot be deleted while it is in the album (take it out of the album); and while it is a picture of the characters Mira (take it off them)`): the [album](#album), characters, [templates](#templates-and-flows) that take it as a reference, an edit still to be made of it, a step of a run still going that will. |
| `GET /api/album?labels=&kind=&offset=&limit=` | The pictures of the [album](#album), the last put in first: of every label of `labels` (their ids, separated by commas) and of one `kind` (`gacha`, `edit` or `import`) when they are told, from `offset` on (0 when not told), `limit` of them (default 50, at most 200). Answers `{"pictures", "total", "offset", "limit"}`, `total` being how many there are of what was asked for; each picture is told as `GET /api/finals/{id}` tells it, with its `album`, `added`, `labels`, `picture` and `small`. |
| `GET /api/album/{id}` | One picture of the album; 404 when it is not in it. |
| `PUT /api/album/{id}` | Puts a finished picture in the album (once: putting it again changes nothing). Answers it as `GET` does; 404 when it is no finished picture, 409 when it is not drawn yet. |
| `DELETE /api/album/{id}` | Takes a picture out of the album, with its labels; it stays on the shelf. |
| `PUT /api/album/{id}/labels/{label}` | Puts a label on a picture, and the picture in the album when it is not in it. Answers it as `GET` does; 404 when there is no such label. |
| `DELETE /api/album/{id}/labels/{label}` | Takes a label off a picture, which stays in the album. |
| `GET /api/labels` | The labels by their names, each with its `id`, `name`, `reading`, how many pictures bear it (`count`), `created` and `updated`; and how many pictures the album holds (`album`). |
| `POST /api/labels` | Names a label: `{"name", "reading"?}`. Answers 201, 400 when the name is empty or longer than 100 characters, and 409 when another label has the name (as names are told apart). |
| `PUT /api/labels/{id}` | Renames a label, as `POST` names one. |
| `DELETE /api/labels/{id}` | Lets a label go: it is taken off its pictures, which stay in the album. |
| `POST /api/inbox?sender=&note=&source=&name=` | Hands a picture in to the [inbox](#inbox): the body is the picture (PNG, JPEG or WebP, sent as `Content-Type: image/…`, 64 MiB at most), with who sends it (`sender`, 40 characters at most), what they ask of it (`note`, 500 at most) and, if they tell, where it came from (`source`) and the name of its file (`name`), 200 each at most. Answers 201 with it as `GET /api/inbox/{id}` tells it; 400 with why when a field or the picture will not do (of another kind, broken, larger than 8192 pixels a side or 40 megapixels), 415 when the body is not told to be a picture, and 409 while the inbox holds 100 pictures. |
| `GET /api/inbox` | The pictures of the inbox, in the order they came, and how many: `{"count", "items"}`, each with its `id`, `sender`, `note`, `source`, `name`, `width`, `height`, when it came (`received`) and where it is fetched whole (`picture`) and small (`small`). |
| `GET /api/inbox/{id}` | One picture of the inbox. |
| `GET /api/inbox/{id}/picture`, `GET /api/inbox/{id}/small` | The picture of the inbox, as PNG; and shrunk to a WebP whose longest side is 384px. |
| `POST /api/inbox/{id}/take` | Takes a picture of the inbox onto the shelf, as a picture brought (named by its file, or by who sent it): `{"album"?, "labels"?}`, into the album as well when `album` is true or `labels` (ids) are put on it. Answers 201 with the finished picture; 404 when it is not in the inbox or a label is not there. It leaves the inbox. |
| `DELETE /api/inbox/{id}` | Throws a picture of the inbox away. |
| `POST /api/edits` | Has a model that [edits pictures](#edits) make finished pictures: `{"model", "inputs"?, "prompt", "width"?, "height"?, "count", "seed"?}`, `inputs` being ids of the shelf in the order the prompt counts them. Answers 201 with the edit (`id`, `created`, `recipe`, `finals`), 404 when an input is not on the shelf, 409 when one is not drawn yet. |
| `GET /api/edits/{id}` | One edit with its finished pictures. |
| `POST /api/edits/many` | Has several models that edit pictures each make the same edit, to be laid side by side: `{"models", "inputs"?, "prompt", "width"?, "height"?, "count", "seed"?}`, `models` being 1 to 8 ids, each once; every edit takes the same pictures, prompt and seeds (one chosen for all when not told). Every model is checked before any edit is asked for. Answers 201 with `{"edits": [...]}`, each as `POST /api/edits` answers it, in the order of `models`. |
| `GET /api/templates` | The [templates](#templates-and-flows), the last changed first: `{"templates": [...]}`, each with its `id`, `name`, `reading`, `model` and `prompt` (of a model), `references` (ids of the shelf), `count`, `tool` and `tool_id` (of a tool), `created` and `updated`. |
| `POST /api/templates` | Keeps a template: `{"name", "reading"?, "model", "prompt", "references"?, "count"?}` of a model that edits pictures, or `{"name", "reading"?, "tool", "tool_id"?}` of a tool (`upscale` or `cutout`). Answers 201, 400 with why it will not do, 404 when a reference is not on the shelf, and 409 when another template has the name or a reference is not drawn yet. |
| `GET /api/templates/{id}` | One template. |
| `PUT /api/templates/{id}` | Changes a template, as `POST` keeps one. |
| `DELETE /api/templates/{id}` | Removes a template; its references stay on the shelf. Answers 409, naming them, while flows take it. |
| `POST /api/templates/{id}/apply` | Has a template edit a picture of the shelf: `{"picture", "seed"?}`. Answers 201 with an edit, as `POST /api/edits` (or `POST /api/upscales`, `POST /api/cutouts`) does. |
| `GET /api/flows` | The flows, the last changed first: `{"flows": [...]}`, each with its `id`, `name`, `reading`, `steps` (each `template` and its `name`), `created` and `updated`. |
| `POST /api/flows` | Keeps a flow: `{"name", "reading"?, "steps"}`, `steps` being the ids of 1 to 10 templates in their order (one may come twice). Answers 201, 404 when a template is not there, and 409 when another flow has the name. |
| `GET /api/flows/{id}`, `PUT /api/flows/{id}`, `DELETE /api/flows/{id}` | One flow; changes it, as `POST` keeps one; removes it (its runs stay). |
| `POST /api/flows/{id}/runs` | Runs a flow from a picture of the shelf: `{"picture", "seed"?}`. Every step is written down and checked first, and the first asked for; answers 201 with the run, as `GET /api/runs/{id}` tells it, or as applying a template is refused. |
| `GET /api/runs?before=&limit=` | The runs, the last first (default 20, at most 100): `{"runs": [...]}`. |
| `GET /api/runs/{id}` | One run: its `id`, the `flow` (while it is there), its `name`, the `picture` it began from and whether it was deleted from the shelf since (`picture_deleted`), its `state` (`running`, `done`, `failed` or `cancelled`), why it failed (`error`, naming the step), `created`, `updated`, and its `steps`, each with its `template`, `name`, what it `does` (`edit`, `upscale` or `cutout`), its `model`, the `edit` it made (while it is there), the `picture` it handed on once it did and whether that was deleted from the shelf since (`picture_deleted`), and its `state`: `pending` until the step before has made its picture, then as its pictures stand (`waiting`, `running`), and once it ended, as it ended (`done`, `failed` or `cancelled`), whatever is deleted later; `skipped` for a step the run stopped before, which was never asked for. |
| `DELETE /api/runs/{id}` | Lets the record of a run that ended go; the pictures it made stay on the shelf. Answers 409 while it goes: cancel it first. |
| `POST /api/runs/{id}/cancel` | Stops a run at the step it is at, cancelling its pictures still to be drawn. Answers the run; one that ended stays as it is. |
| `POST /api/inpaints` | Has a model of SDXL draw a finished picture again where a mask paints ([Inpaints](#inpaints)): `{"picture", "mask", "model", "positive", "negative"?, "strength"?, "count", "seed"?}`, `mask` being a PNG of the size of the picture, white where it is drawn again, as a data URL (`data:image/png;base64,...`) or base64, of 16 MiB at most. Its size is read before its pixels. Answers 201 with an edit (its `recipe` has the `strength` and the picture as its one input), 400 when the mask or the model will not do, 404 when the picture is not on the shelf, and 409 while ComfyUI lacks the nodes it is drawn with. |
| `POST /api/upscales` | Has a [tool](#upscales-and-cutouts) make a finished picture twice as large each way: `{"picture", "tool"?}`, `tool` being the id of a tool that upscales (the first whose files ComfyUI has when not told). Answers 201 with an edit, whose `recipe` has the `tool` (`upscale`), the tool's id as its `model`, the picture as its one input, the size made as the `width` and `height` of its `settings` and no prompt; 400 when the tool will not do, the picture made would be larger than a picture of the shelf, or ComfyUI lacks a file of the tool; 404 when the picture is not on the shelf; 409 when it is not drawn yet, or while ComfyUI lacks the nodes of the tool. |
| `POST /api/cutouts` | Has a tool take the background out of a finished picture, leaving it transparent: as `POST /api/upscales`, its `tool` being `cutout`, and its picture of the size of the one it was made from. |
| `POST /api/imports?name=` | Keeps the picture of the body (PNG, JPEG or WebP, sent as `Content-Type: image/…`) on the shelf. Answers 201 with it, 415 when it is not told to be a picture, or 400 when it is of another kind, broken or too large. |
| `GET /api/characters` | The [characters](#characters), the last changed first, each as `GET /api/characters/{id}` tells it. |
| `POST /api/characters` | Keeps a character: `{"name", "reading"?, "memo"?, "tags"?, "description"?, "voice_id"?, "pictures"?: [{"id", "role"?}]}`. Answers 201, 409 when another character has the name or a picture is not drawn, 404 when a picture is not on the shelf. |
| `GET /api/characters/{id}` | A character: its `id`, `name`, `reading`, `memo`, `tags`, `description`, `voice_id`, `created`, `updated`, and its `pictures` in their order, each with its `id`, `role`, `width`, `height` and where it is fetched whole (`picture`) and small (`small`). |
| `PATCH /api/characters/{id}` | Changes what is given of a character, as `POST` keeps one; `pictures` given take the place of all it held (to add, take off, turn round or change a role), and an empty `reading` or `voice_id` lets it go. |
| `DELETE /api/characters/{id}` | Removes a character. Its pictures stay on the shelf. |
| `GET /api/finals/{id}/picture` | The finished picture, as PNG. |
| `GET /api/finals/{id}/small` | The finished picture shrunk to a WebP whose longest side is 384px, as a draft is. |
| `GET /api/queue?after=` | Where the queue stands: `revision`, the job being drawn, how many wait, why ComfyUI cannot be reached while it cannot, how many pictures wait in the [inbox](#inbox) (`inbox`), and whether anyone [holds it](#holding-the-queue) (`held`) and who, why and until when (`holds`). |
| `GET /api/hold?wait=` | Where the [hold of the queue](#holding-the-queue) stands, as video-desk tells it: `held`, `holds` (each `by`, `reason`, `since_unix` and `until_unix`, `null` for one until it is lifted), how many jobs are being drawn (`making`) and wait (`queued`), and whether nothing is being drawn (`idle`). With `wait`, answers once it is idle, or after so many seconds (600 at most). |
| `PUT /api/hold` | Holds the queue: `{"by", "reason", "minutes"?}`, `by` naming who holds it (40 characters at most), `reason` what for (120 at most), `minutes` how long (1 to 240, 30 when left out, `null` until it is lifted). A hold of the same `by` takes the place of the one before and keeps its beginning. Answers as `GET` does, or 400 with why. |
| `DELETE /api/hold?by=` | Lifts the hold of `by`, or every hold without it. Answers as `GET` does. |
| `GET /api/tags/dictionary` | The [tag dictionary](#tag-dictionary) in use (`installed`: its `version`, when it was `built` and how many `tags` are shown, or `null`), the version pinned (`latest`) and whether the one in use is it (`current`), the sources with their licenses, and the fetch running or the last one (`fetch`: `state` is `idle`, `running`, `done`, `failed` or `stopped`, with `stage`, `source`, `done` and `total` while it runs, and `error`). |
| `POST /api/tags/dictionary/fetch` | Fetches the tag dictionary anew in the background. Answers 202, or 409 while a fetch runs. |
| `POST /api/tags/dictionary/cancel` | Stops the fetch running. The dictionary in use stays. |
| `DELETE /api/tags/dictionary` | Removes the tag dictionary. The user's overrides stay. Answers 409 while a fetch runs. |
| `GET /api/tags/suggest?q=&limit=&model=` | The candidates for what is typed: the [prompt sets](#prompt-sets) it finds (`kind` `set`, with `id`, `label`, `reading`, what `matched` and the prompt to write as `insert`), the [characters](#characters) it finds (`kind` `character`, with `id`, `name`, `reading`, what `matched` and `insert`: its tags for a model prompted with tags, its description for one prompted with words, as the `model` tells), with a `model` the fetched [LoRAs](#loras) of its family whose name or title begins with it (`kind` `lora`, with `id`, `name`, `title`, `strength` and `insert`, five at most), and the tags (default 20, at most 100), each with `kind` (`tag`), `name`, `type`, `category`, `slot`, `posts`, `ja`, `reading`, whether it is `overridden`, what of it `matched` (`name`, `alias`, `ja` or `reading`), and what to write in a prompt when it is chosen (`insert`, such as `red hair`). |
| `GET /api/loras?family=` | The [LoRAs](#loras), the last added first, of one family when it is given, and whether LoRAs can be installed (`installs`). Each has its `id`, `name`, `title`, `version`, the `site`, `model_id` and `version_id` it came from and the `page` that shows it, its `base_model`, `family` (`null` while undecided), `trained_words`, `strength`, `size`, the fetch's `state` (`waiting`, `fetching`, `ready`, `failed` or `stopped`), `error` and `progress` (`done` and `total` bytes while it is fetched), a `preview` image (`url` and age `level`, or `null`), `created` and `updated`, and what a prompt is written with when it is chosen (`insert`), as `GET /api/tags/suggest` gives it. |
| `POST /api/loras` | Installs a LoRA: `{"source", "version"?, "name"?}`. Answers 201 with it waiting to be fetched, 409 when it is installed already, its name is taken or no `comfyui_models` is set, and 400 when the source names no LoRA or no address of Civitai. |
| `GET /api/loras/{id}` | One LoRA. |
| `PATCH /api/loras/{id}` | Changes a LoRA: `{"name"?, "strength"?, "trained_words"?, "family"?}`; a `family` of `null` leaves it undecided. |
| `DELETE /api/loras/{id}` | Stops the fetch of a LoRA and removes it with its file. |
| `POST /api/loras/{id}/cancel` | Stops the fetch of a LoRA. What came is kept. |
| `POST /api/loras/{id}/fetch` | Fetches a stopped or failed LoRA again, from where it was. |
| `GET /api/loras/{id}/preview` | The preview of a LoRA, fetched from Civitai by the server. 404 when it has none. |
| `GET /api/civitai` | Whether the key of Civitai is kept: `{"key": true}`. The key itself is never answered. |
| `PUT /api/civitai/key` | Keeps the key of Civitai: `{"key"}`. Answers 204. |
| `DELETE /api/civitai/key` | Lets the key of Civitai go. |
| `GET /api/tags/categories` | The categories of the tags and their slots, with how many tags each holds. |
| `GET /api/tags?slot=&q=&offset=&limit=` | The tags of a slot (or of a category, with `category=` instead), those whose name, Japanese name or reading holds what `q` reads as (romaji as kana too), the most used first (default 50, at most 500), each with what to write in a prompt (`insert`), and how many there are (`total`). |
| `GET /api/tags/entry?name=` | One tag, with its aliases, its other Japanese names (`ja_more`), what the dictionary says of it (`dictionary`) and the user's override (`override`). |
| `GET /api/tags/overrides` | The tags the user has overrides of, the last changed first. |
| `PUT /api/tags/overrides` | Keeps the user's own Japanese name, reading and slot of a tag: `{"name", "ja"?, "reading"?, "slot"?}`. |
| `DELETE /api/tags/overrides?name=` | Removes the user's override of a tag. |

A gacha takes the settings the catalog recommends for its model when it is asked for (size,
steps, guidance, sampler, scheduler and the share of the steps a draft runs). Its finished
pictures are drawn with the same settings even if the catalog changes later. `width` and
`height` are multiples of 16 from 256 to 2048, `count` is from 1 to 100, and the candidates
take consecutive seeds from `seed`, or from a random one when it is left out. Seeds are at most
2<sup>53</sup> − 1.

### The queue

The server gives ComfyUI one job at a time. Finished pictures go before the drafts that wait,
and each kind is drawn in the order it was asked for. A cancelled job that ComfyUI is making is
interrupted there. When the server stops or crashes, the job it was drawing is taken up again at
the next start: its picture is fetched if ComfyUI finished it meanwhile, and it is given again if
ComfyUI no longer knows of it. While ComfyUI cannot be reached, jobs wait instead of failing.

Once a job has ended (its picture kept, or it failed or was cancelled), the server takes what it
left in ComfyUI out: its prompt from ComfyUI's history (`POST /history` with `delete`; one
stopped while it was made once it has ended there), and the pictures uploaded for it (see
[Edits](#edits)) that no job still to be drawn takes, written over with a blank picture of one
transparent pixel, as ComfyUI has no way to delete what was uploaded. The prompt is taken out
only after the picture is kept, so a restart can still take up the job until then; a picture
written over is uploaded again by the next job that takes it. Nothing of this is a setting: the
server keeps its own record of every job, so what it takes out serves nobody, and leaving it
would keep the prompts in ComfyUI. What ComfyUI does not take out (it cannot be reached) is left
to whoever runs it.

To follow progress, call `GET /api/queue?after=<revision>` with the last `revision` you saw. It
answers at once when something changed, and otherwise waits up to 25 seconds for a change.
Then read the gachas or finished pictures you show again.

```sh
curl -s -X POST http://127.0.0.1:5020/api/gachas -H 'content-type: application/json' \
  -d '{"model": "anima-turbo-v1.2", "positive": "a lighthouse on a cliff at dusk", "count": 25}'
```

### Holding the queue

Another tool or an agent that shares the GPU can hold the queue for a while, as it holds that of
video-desk, in the same words and with the same answers: while anyone holds it, the job being
drawn is drawn to its end and no other is given to ComfyUI; what is asked for meanwhile is
queued, and drawn once the last hold is lifted or runs out. The holds are kept in the database
before they are answered, so a restart keeps them, and one that ran out meanwhile is taken out.

```sh
curl -s -X PUT http://127.0.0.1:5020/api/hold -H 'content-type: application/json' \
  -d '{"by": "renderer", "reason": "batch render", "minutes": 30}'
curl -s 'http://127.0.0.1:5020/api/hold?wait=600'
curl -s -X DELETE 'http://127.0.0.1:5020/api/hold?by=renderer'
```

The same are MCP tools over streamable HTTP at `/mcp` (`queue_status`, `queue_hold`,
`queue_resume`), each answering as `GET /api/hold` does. `queue_hold` takes `by`, `reason`,
`minutes` (1 to 240, 30 when left out: unlike the HTTP API, a hold over MCP always runs out by
itself) and `wait_seconds`; `queue_status` takes `wait_seconds`; `queue_resume` lifts the hold
of `by` alone. The endpoint keeps no session, so a client is answered after a restart as before.
It answers the names the server answers ([Names it answers](#names-it-answers)), and refuses a
page of another site as the API does; a client of MCP, which sends no `Origin`, passes.

## Prompts

A prompt is written one way for every model: items separated by commas or line breaks. An item
is a tag, by its name in the [tag dictionary](#tag-dictionary) written with spaces, underscores
or neither (`red hair`, `red_hair` and `redhair` are the same tag), or text, which is sent as it
is written. An item that is only an alias of a tag (`redhead`) stays text, sent as written: the
alias becomes the tag only when the tag is chosen from the completion, whose `insert` is the
tag's name. Either can be weighted:

- `(red hair:1.2)` sets the weight of what the brackets hold, and `(red hair, blue eyes:0.8)`
  weighs each item inside;
- `(red hair)` multiplies the weight by 1.1 when the brackets hold the whole item, and nested
  brackets multiply again, while a number inside sets the weight anew, as ComfyUI reads them;
- a bracket with a weight inside an item splits it where it stands: `red (hair:1.2)` is two
  items.

Any other bracket is part of the item, as in `akagi (kancolle)`, as is a bracket left open or one
that closes nothing. `\(`, `\)`, `\,` and `\\` write a bracket, a comma and a backslash. Without a
dictionary every item is text; the brackets and weights are read all the same. While the
[restricted categories](#restricted-categories) are off, their tags are read as text.
Brackets deeper than 32 are part of the item too. A prompt (the positive, the negative, the
instruction of an edit), the prompt of a [prompt set](#prompt-sets), and the memo, tags and
description of a [character](#characters) are 20,000 characters each at most; a longer one is
refused with 400, naming it.

When a gacha is asked for, the server keeps its prompts as written and writes them for the
family of its model; its drafts and their finished pictures are all sent that text. A gacha of
an earlier version is sent its prompts as they were written, so it draws the same pictures.

| Family | Tags | Artists | Weights | Brackets in text | Why |
| --- | --- | --- | --- | --- | --- |
| `sdxl` | Spaces for underscores; score tags (`score_9`) keep theirs | As their name | `(red hair:1.2)` | Escaped: `\(` | The CLIP encoders, whose weights ComfyUI reads; the cards of Illustrious XL write Danbooru tags with spaces |
| `anima` | As `sdxl` | `@name` | `(red hair:1.2)`; the card advises higher weights than for SDXL, such as 2 | Escaped | [Anima's card](https://huggingface.co/circlestone-labs/Anima): lowercase tags with spaces but for the score tags, artists with `@`; ComfyUI scales the output of its LLM adapter by the weights |
| `krea2` | Spaces for underscores | As their name | Left out | As written | Qwen3-VL, whose tokenizer ComfyUI runs without weights, so a weight would reach the model as text; Krea 2 is prompted in natural language |
| `moss-image` | As `sdxl` | `@name` | Left out | As written | Qwen3.5, run without weights as well; [MOSS-Image's user guide](https://github.com/OpenMOSS/MOSS-Image/blob/main/USERGUIDE.md) writes tag sequences as Anima does (`@foo bar`) |
| `minimax-h3-image`, `p-h3-image` | Spaces for underscores | As their name | Left out | As written | Qwen3-VL in ComfyUI's minimax tokenizer, run without weights; a picture is named `<Picture 1>` as the nodes name it |
| `qwen-image-2.1` | Spaces for underscores | As their name | Left out | As written | Qwen3-VL, run without weights; a picture is named `<image1>` as its tokenizer names it |

The items are joined by `, `, and a line break between two items is kept. Text keeps its case
and its underscores. Compared with sending a plain prompt as it is, the spaces around commas are
evened out, the tags of the dictionary are written as the family writes them, a bracket around
part of an item without a number is text (ComfyUI would have read it as emphasis), and weights
are left out for `krea2` and `moss-image`, which would have read them as text.

### Prompt sets

A prompt set keeps a prompt, written as above, under a label, to be put into another prompt
whole. Its reading, in kana, is the user's to give; a label in kana alone reads as it is
written. Labels are told apart as tags are, so `My set`, `my_set` and `MY  SET` are one label:
a second set of it is refused. `GET /api/tags/suggest` finds a set by its label and reading as
it finds tags: by romaji, kana, the beginning of the label or of a word of it, or inside a
Japanese label. Sets found from a beginning come before the tags (but after a tag named as
typed), the others after them, five sets at most, which push out no tag. A set's `insert` is its prompt. Sets work without a
dictionary.

### Converting prompts

With an `llm` in the settings, a prompt is converted when the user asks, and only then: tags
into one paragraph of English that a model prompted with words reads, or words into tags as
Danbooru names them, or an instruction of an edit, in any language, into one paragraph of
English for the models that edit pictures. The LLM is given the instructions in
[`src/convert_to_words.txt`](src/convert_to_words.txt),
[`src/convert_to_tags.txt`](src/convert_to_tags.txt) and
[`src/convert_to_instruction.txt`](src/convert_to_instruction.txt), and asked to answer JSON of a schema
(`llama-server` keeps its keys in order); what is around the JSON (a preface, a fence, quotes)
is left out, and an answer that is empty, longer than 4000 characters or of no JSON fails.

What the LLM cannot keep is held back from it:

- the LoRAs the prompt names are put back after its answer, in their order: on the line after
  the paragraph, or after the tags;
- a weight is not given to the LLM: tags into words lose their weights, which words cannot
  carry; words into tags give a weight back to the tag of the same words (of one thing or of
  many: `(sunflowers:1.2)` weighs `sunflower`).

Tags are written as [Prompts](#prompts) reads them, with spaces between their words, each once:
those of the dictionary are read as its tags, the others as text, as any prompt is. A prompt is
converted at a time: one asked for while another is converted is refused, to be asked again.
The prompt is not written in any one family's way; it is sent as its model's family reads it,
as every prompt is.

### History

Each gacha asked for adds its prompts, as they were written, to the history, and each edit its
prompt with the pictures it was made from, when it is asked for, whether it is drawn or not.
An entry tells which it was (`kind`), so that it is taken back to a gacha or to an edit; the
same words asked for as a gacha and as an edit are two entries. A prompt used again is the same
entry, which keeps the model, the size, the count, the first seed and the pictures it was used
with last, and counts its uses. Two prompts
are the same when they have the same items, each with the same text and weight, and the same
line breaks between them: spaces around items, runs of spaces, empty items and a line break at
the end make no difference, while case, the order of the items and the negative prompt do. The
picture of an entry is the finished picture of its last gacha or edit drawn last, or else the
first candidate of its gacha drawn. An entry outlasts its gacha, without a picture once the gacha and its finished
pictures are deleted. A search finds the entries that hold every word it is given, in either
prompt and in any case. The gachas made before the history was kept join it when the server
first opens the database.

## LoRAs

With `comfyui_models` set, the server installs LoRAs (including LyCORIS and DoRA) from
[Civitai](https://civitai.com) or [Civitai.red](https://civitai.red) into
`loras/image-desk/<desk>/civitai-<version>.safetensors` of the models folder of ComfyUI, `<desk>`
being the number of the database of the server (16 hex digits). So servers that share a ComfyUI
and its models folder (each with a state directory of its own) never share a LoRA, nor its part
while it is fetched: one deletes its own file alone. A LoRA installed by an earlier version, in
`loras/image-desk/` itself, stays there and is drawn from and deleted there. A LoRA is asked
for by the address of its model (`https://civitai.com/models/12345`, with `?modelVersionId=` or
not), by the address of a download (`/api/download/models/<version>`), by the number of its model,
or as `<model>@<version>`. A `version` given beside it takes the place of the one in the address;
without one, the latest version of the model is installed. Only its SafeTensors file is fetched,
and its SHA-256 is checked against what Civitai tells.

The server asks Civitai alone: an address of another site, of another scheme than https or of
another port is refused, as is a version whose file is not at `https://civitai.com` or
`https://civitai.red` (from where Civitai may send the fetch on to where it keeps the file).
An answer of Civitai's API is read to 8 MiB at most, and the file of a LoRA is 4 GiB at most.
A build with debug assertions, as the tests are, also takes the origin
`IMAGE_DESK_CIVITAI_STAND_IN` names as Civitai, where the tests stand in for it; a release
build reads no such variable.

The fetches run in the background, one after another, in the order they were asked for. A fetch
stopped, cut off on the way or by a stop of the server keeps what came, and takes up from there;
a file that does not match what Civitai tells is thrown away. The fetch the server was running
when it stopped is taken up again at its next start. Progress is told by `GET /api/loras`, so a
page opened again sees where each fetch is.

Each LoRA has a name that a prompt writes it by: lowercase letters, digits, `_`, `.` and `-`,
beginning with a letter or digit, at most 64 characters, and none other's. It is made of the
title of the model unless one is given, and can be changed. A prompt draws with a LoRA by naming
it as an item of its own, anywhere in the prompt:

```text
a lighthouse on a cliff, <lora:sea_view:0.8>, blue sky
```

The strength is from -5 to 5; without one (`<lora:sea_view>`) the LoRA's own is used: 1,
unless it was changed with `PATCH /api/loras/{id}`. The item is not sent as text: the line breaks around it stay,
and the model is drawn with the LoRA, after the LoRAs of the catalog, at the strength written.
The drafts of a gacha and their finished pictures are drawn with the same LoRAs. A LoRA named in
either prompt is drawn with once, at the strength it was first named with. A gacha is refused,
with the reason, when a LoRA it names is not installed, not yet fetched, of no family known, of
another family than its model, or written at a strength beyond -5 to 5; `POST /api/prompts/preview` tells the same of each item.
Choosing a LoRA from `GET /api/tags/suggest` writes it with its strength and its trained words.

The family of a LoRA comes from the base model Civitai tells:

| Base model on Civitai | Family | Loaded by | Why |
| --- | --- | --- | --- |
| `SDXL 1.0`, `SDXL 0.9`, `SDXL Lightning`, `SDXL Hyper`, `SDXL Distilled`, `Pony`, `Illustrious`, `NoobAI` | `sdxl` | `LoraLoader`, on the model and the CLIP encoders at the same strength | A LoRA of SDXL trains its CLIP encoders as well, and `<lora:name:w>` weighs both in the front ends that wrote it first |
| `Anima` | `anima` | `LoraLoaderModelOnly` | ComfyUI's workflow templates of these models load LoRAs on the model alone: their text encoders are language models a LoRA of them does not train |
| `Krea 2` | `krea2` | `LoraLoaderModelOnly` | As above |
| `MOSS Image` | `moss-image` | `LoraLoaderModelOnly` | As above |

Any other base model leaves the family undecided: such a LoRA is installed but not drawn with
until the user chooses its family with `PATCH /api/loras/{id}`.

Civitai and Civitai.red answer the same API (`/api/v1/models/{id}`,
`/api/v1/model-versions/{id}`) with the same fields; a LoRA is fetched from the site it was asked
at. Some LoRAs are downloaded only by a signed-in user: the download is then sent to the sign-in
page, and the fetch fails asking for an API key. The key, made in the account settings of
Civitai, is kept in the database with `PUT /api/civitai/key`, and is sent only to Civitai and
Civitai.red over HTTPS, as an `Authorization` header, never in an address. The API tells only
whether a key is kept, and the key is not written to the log or to an error.

The `preview` of a LoRA is the first of its images for all ages while the
[restricted categories](#restricted-categories) are off, and the first of its images while they
are on. Its `url` is the server's own (`/api/loras/{id}/preview`): the server fetches the image
from Civitai's host of images (`https://image.civitai.com`, 16 MiB at most) and gives it if it
is a PNG, JPEG, WebP or GIF, so that the page asks no other site.

## Edits

A model that edits pictures makes finished pictures from pictures of the shelf, as a prompt (the
instruction) tells: the first picture is the one it changes, the others are references, and the
prompt names them `<Picture 1>`, `<Picture 2>`, ... (or `<image1>`, ..., which is the same). With
no picture, it makes them from the words alone. An edit draws no drafts: it makes one finished
picture for each seed, which is queued as the finished pictures of the gachas are, and the
pictures are chosen from among the finished ones.

The shelf holds every finished picture by one id: those of the gachas, those of the edits, and
those the user brought (`POST /api/imports`, PNG, JPEG or WebP, up to 8192 pixels a side and 40
megapixels, kept as PNG; a JPEG is turned upright as its EXIF orientation tells, and a PNG is
written anew with its pixels, their kind and depth, its palette and transparency and what it
tells of its colours, nothing else of it). Any of them can be a picture of an edit, so a picture drawn by one
model can be changed by another, and the result by a third. A picture an edit still to be made
takes cannot be deleted; once the edit is made, it can, and the edit still names it.

The prompt is read as [Prompts](#prompts) tells, and written as these models read it: no weights
(their text encoders are Qwen language models, which ComfyUI runs without weights), tags with
spaces, and the pictures named as the family names them. A [LoRA](#loras) of the family applies as
in a gacha, on the model alone (`LoraLoaderModelOnly`).

| Family | Pictures at most | Largest picture | Nodes | Pictures named | Sampled |
| --- | --- | --- | --- | --- | --- |
| `minimax-h3-image` | 16 | 4096x4096 (16 MP) | `MiniMaxH3ImageConditioning`, each picture brought to a multiple of 32 (`ResizeImageMaskNode`) | `<Picture 1>` | Its scheduler's steps, without guidance |
| `p-h3-image` | 8 | 2912x2912 (8 MP) | `PH3ImageConditioning`, the model shifted at 1.0 both ways (`MiniMaxH3SigmaShift`) | `<Picture 1>` | Its `sigmas`, without guidance |
| `qwen-image-2.1` | 10 | 2048x2048 (4 MP) | `QwenImage21Cache`, `TextEncodeQwenImage21` at the resolution of the size, alpha taken off the picture made | `<image1>` | Its `sigmas`, or its scheduler's steps; guided by a negative of one space where the cfg is not 1 |

The numbers are those the makers of each give ([MiniMax H3-Image](https://huggingface.co/MiniMaxAI/MiniMax-H3-Image),
[P-Image-OSS](https://huggingface.co/PrunaAI/P-Image-OSS-Comfy), [Qwen-Image 2.1](https://huggingface.co/Qwen/Qwen-Image-2.1)),
and the graphs are wired as ComfyUI's own workflows for them, without their prompt upsamplers.
The pictures made have the shape of the first picture, at its own area or at the area of the
`width` and `height` asked for, each side on a grid of 32 pixels, brought down within the largest
picture of the family. From words alone, they have the size asked for, or the one the catalog
recommends.

The pictures of an edit (and that of an inpaint, an upscale or a cutout) are uploaded into
ComfyUI's input, as they are kept (with their alpha), into the folder `image-desk`, each named
by the SHA-256 of its PNG and the number of the database of the server
(`input/image-desk/<sha256>-<desk>.png`), so that a picture is one file however often it is
edited, and two servers on one ComfyUI never share one. An upload is trusted for 10 minutes and
uploaded again after that. Once no job still to be drawn takes it, the server writes a blank
picture over it ([The queue](#the-queue)); the files stay, for whoever runs ComfyUI to clean.

## Inpaints

An inpaint draws a finished picture of the shelf again where a mask paints, with a model of
SDXL, to change a face, an expression or a thing; what the mask does not paint stays as it was,
to the pixel. The mask is a PNG of the size of the picture, white (its red at least 26 of 255)
where it paints; one of another size, one that paints nothing or all of the picture, and one
that is no PNG are refused. It is kept with the inpaint, not on the shelf. The `strength` (above
0, at most 1, 0.75 when not told) is the share of the schedule drawn again: low keeps more of the
picture, 1 draws the part anew. The prompts are written and their LoRAs applied as in a gacha.
An inpaint is an edit with its one picture and its mask: its pictures are finished pictures of
the shelf, queued as the edits are.

The part the mask paints is cropped with its context (twice the size of what it paints), drawn
at the 1024x1024 SDXL draws best, conditioned on as an inpaint (`InpaintModelConditioning`),
led by the mask (`DifferentialDiffusion`), and stitched back into the picture. The crop grows
no mask, fills no hole and blends nothing beyond the mask, so the picture ComfyUI makes is the
original where the mask does not paint; the desk then puts the original's pixels there all the
same (and its alpha), so that a picture of another form changes no pixel either. A mask with
soft edges blends what is drawn into the picture within what it paints.

The crop and the stitch are the nodes `InpaintCropImproved` and `InpaintStitchImproved` of
[ComfyUI-Inpaint-CropAndStitch](https://github.com/lquesada/ComfyUI-Inpaint-CropAndStitch) (GPL-3.0),
which ComfyUI does not bring: the desk is drawn with commit
`6005efc02f7745649118edd89cdd084c2b9bd3ae` of it, which needs nothing more than ComfyUI. Clone it
into `custom_nodes/` and check that commit out. Without it, an inpaint is refused with the reason,
and `GET /api/models` tells `inpaint: false`; everything else works.

## Upscales and cutouts

Two tools each do one thing with a finished picture of the shelf, without a prompt: an upscale
makes it twice as large each way, and a cutout takes its background out, leaving it transparent.
What a tool makes is a finished picture of the shelf, made as an edit of its one picture and
queued as the edits are; its recipe tells what was done (`tool`), by which tool (`model`, the
tool's id) and to which picture (`inputs`), and holds no prompt, so it joins no
[history](#history). A tool is chosen by its id, or is the first of the catalogs that does the
work whose files ComfyUI has.

| Does | Built-in tool (`kind`) | Nodes | Files |
| --- | --- | --- | --- |
| `upscale` | Kandinsky ImageSR 2.0 (`kandinsky-imagesr`) | `KandinskySRModelLoader`, `KandinskySRUpscale` of [ComfyUI-KSR-Unofficial](https://github.com/the-aSak/ComfyUI-KSR-Unofficial) (commit `d4d6038c91edf41ce6785ab36b848fe557d4c55e`) | `diffusion_models/kandinsky_imagesr_2.0.safetensors` (10.3 GB, [Kandinsky Lab's model](https://huggingface.co/kandinskylab/Kandinsky-ImageSR-2.0) as one file, MIT), the FLUX.1 VAE `vae/ae.safetensors` (335 MB, Apache-2.0) |
| `cutout` | BEN3 (`ben3`) | `BEN3RemoveBackground` of image-desk's own node ([`nodes/image-desk-ben3`](nodes/image-desk-ben3)) | `ben3/ben3.pth` (465 MB, [PramaLLC/BEN3](https://huggingface.co/PramaLLC/BEN3): the MIT License, "subject to applicable third-party licensing terms", as its model card releases it; the file holds the whole state of its DINOv3 ViT-B/16 encoder) |

An upscale is run as its makers' reference runs it: twice, at creativity 4 of 8, its tiles
overlapping by a quarter, one tile at a time, its weights as they are (bf16). It is refused when
the picture it makes would be larger than a picture of the shelf (8192 pixels a side and 40
megapixels), that is for one of more than 4096 pixels a side or 10 megapixels. Kandinsky
ImageSR draws the colours alone: of a transparent picture (one cut out before), the desk grows
the alpha to the size made and puts it back, so that what was transparent stays so.

A cutout is of the size of its picture, transparent where BEN3 finds background (`background:
transparent`, `precision: fp16`, one picture at a time). Its PNG keeps the alpha, and so do its
small WebP (a lossy picture with its alpha written beside it without loss), and an edit or a
tool it is given to (uploaded as it is).

`GET /api/models` tells of each tool whether ComfyUI has its files and its nodes; a tool that
lacks either is refused with the reason. `BEN3RemoveBackground` takes `image`, `model_name` (a
file of `models/ben3/`), `background` (`transparent`, `white`, `black` or `green`), `batch_size`
and `precision` (`fp16` or `fp32`), and answers the picture and its mask. Its node is
image-desk's own, in [`nodes/image-desk-ben3`](nodes/image-desk-ben3):
BEN3's network (a DINOv3 ViT-B/16 encoder of transformers and its DPT head, following
[BEN3's code](https://github.com/PramaLLC/BEN3), released under the MIT License "subject to
applicable third-party licensing terms") run in ComfyUI's own memory management.
The [launcher](#launcher) installs it with the nodes of the upscale. Into a ComfyUI of your own,
copy the folder into `ComfyUI/custom_nodes/` and install what its `requirements.txt` lists
(transformers 4.56 or later and OpenCV) with ComfyUI's Python, then start ComfyUI again:

```sh
cp -r nodes/image-desk-ben3 /path/to/ComfyUI/custom_nodes/
/path/to/ComfyUI/venv/bin/python -m pip install -r /path/to/ComfyUI/custom_nodes/image-desk-ben3/requirements.txt
```

When ComfyUI's Python imports `cv2` already (from `opencv-python`), install
`"transformers>=4.56.0"` alone instead, so that two builds of OpenCV do not lie side by side.

## Album

The album holds the finished pictures the user keeps, of gachas, of edits and brought alike: it
is a mark on a picture of the shelf, not a copy of it. Labels, each named once (and read in
kana, if the user gives a reading), are put on pictures of the album, any number on one: a
picture with a label is in the album, and one may be in it without any. A label renamed is
renamed on every picture; a label let go of is taken off them, and they stay in the album. A
picture of the album cannot be deleted until it is taken out of it, and the refusal says so, as
it says what else keeps it (characters, templates, an edit or a run still going).

The album is listed the last put in first, a page at a time, by its labels (every one asked
for) and by what made the pictures; each picture is told with its labels and where its whole
picture and its small one (a WebP of 384 pixels at most) are fetched. Every picture of the shelf
tells as much of itself wherever it is told (whether it is in the album, since when, its labels),
so a page marks the pictures it shows without reading the album. Another tool chooses
pictures this way, and fetches the ones it wants, as the page does: by the labels with their
counts (`GET /api/labels`), the pages of the album (`GET /api/album`) and the pictures
themselves (`GET /api/finals/{id}/small` and `/picture`). The desk knows nothing of who asks.
What another kind of work is not to see is kept by another server of its own, not by labels.

## Inbox

Another tool hands the desk a picture to have something done with it (`POST /api/inbox`), with
who sends it, what they ask, and where it came from, as it tells them: the desk keeps what it is
told as it is, and knows nothing of who sends. A picture handed in waits in the inbox, not on the
shelf nor in the album, until the user opens it: taken, it is brought onto the shelf as a picture
the user brings (into the album too, with labels if the user puts them on), and thrown away, it
is gone; either way it leaves the inbox. The page is told how many wait by the queue
(`GET /api/queue`). The inbox holds 100 pictures at most, and a picture is checked as one the
user brings is (its kind, that it is whole, its size), and kept written anew as PNG in the folder
`inbox` of the state directory. A page of another site cannot hand one in: it is to be sent as a
picture (`Content-Type: image/…`), which no form can send, and the [names and origins the desk
answers](#names-it-answers) are checked.

## Templates and flows

A template keeps an edit under a name, to be applied to any picture of the shelf, which becomes
its first picture: a model that edits pictures with its instruction (written as the prompt of
an edit is), the pictures of the shelf it takes after the first (its references) and how many
pictures it makes; or a [tool](#upscales-and-cutouts) and what it does. A template is applied
as the edit it keeps is asked for (`POST /api/templates/{id}/apply`), and the edit it makes is
an edit as any other. Its references stay on the shelf while it is there: deleting one is
refused, naming it.

A flow keeps templates in their order under a name. A run of it begins from a picture of the
shelf, and each step edits what the step before made, one after another; every picture made
stays on the shelf. A step makes one picture (a template applied alone makes as many as it
says), the first step's seed being the one asked for and each next step's the one after it.
All the steps are written down and checked when the run is asked for, as the edits they make
would be, so that a template changed or removed afterwards changes no run; a step's first
picture is filled in once the step before has made it. A run stops at the first step that makes
no picture: when it failed, the run tells which step and why; when it was cancelled (by
`POST /api/runs/{id}/cancel`, or by cancelling the step's picture), the steps after it are
never asked for, and are told so (`skipped`). A run is kept in the database whole, so a restart
takes it up again where it was. How each step ended is kept as it ended: a picture deleted from
the shelf since leaves the record of the run as it was, and is told deleted. The record of a run
that ended is let go of by `DELETE /api/runs/{id}`, and the pictures it made stay. A template a flow takes cannot be removed, and a picture a step still to come takes as a
reference cannot be deleted.

An instruction may be written in any language and turned into English for these models by the
[LLM](#converting-prompts) (`POST /api/prompts/convert` with `to: instruction`), which keeps
the names of the pictures (`<Picture 1>`) as they are written.

## Characters

A character keeps what draws one person: a name (and a reading in kana, if one is given), a
memo, a prompt of tags (written as [Prompts](#prompts) tells, which may name LoRAs), a description
in words, the id of a voice to be heard with later (`voice_id`, which image-desk does not use),
and pictures of the shelf that show them, in their order, each with its role (the front, the
whole body, a face). Names are told apart as the labels of the prompt sets are, so `Sample One`
and `sample_one` are one name: a second character of it is refused.

`GET /api/characters/{id}` tells all of it at once, with where each picture is fetched whole
and small, for other services to use as they are (a picture is `/api/finals/{id}/picture` of
the desk). The order of the pictures matters: one that takes a few takes them from the first. A picture a character holds is not deleted from the
shelf; removing the character leaves its pictures there. Its pictures can be the pictures of an
edit, as any of the shelf.

A completion finds a character by its name and reading as it finds the prompt sets, and puts
them among the candidates as it puts the sets (five at most). Chosen, it writes its prompt of
tags for a model prompted with tags (`sdxl`, `anima`, `moss-image`), and its description for one
prompted with words (`krea2` and the families that edit pictures); where the one is empty, the
other.

## Tag dictionary

The server keeps a dictionary of Danbooru's tags for writing prompts: each tag with its type
(`general`, `character`, `copyright`, `artist` or `meta`), its category and slot (such as
`appearance:hair`), its post count, its aliases, its Japanese names and their readings in
hiragana. It is not built into the executable. `POST /api/tags/dictionary/fetch` fetches it in
the background from the sources pinned in [`tags.yaml`](tags.yaml), each to its revision,
checked against its SHA-256 and size. A new release can pin new sources: the dictionary in use
is then not the one pinned (`current` is `false`) until it is fetched again. The server works
without a dictionary; a search then finds only the user's own tags.

| Source | What it gives | License |
| --- | --- | --- |
| [Mexes/danbooru-tag-taxonomy](https://huggingface.co/datasets/Mexes/danbooru-tag-taxonomy) | 112,570 tags with their type, category, slot, post count and aliases | CC BY 4.0 (the classification, by Mexes); tag names, aliases and post counts from [Danbooru](https://danbooru.donmai.us) |
| [himamon/ComfyUIJapaneseTagAutoCompleteCSV](https://github.com/himamon/ComfyUIJapaneseTagAutoCompleteCSV) | Japanese names, and the artists the taxonomy leaves out | MIT |
| [PBandDev/danbooru-tag-groups-scraper](https://github.com/PBandDev/danbooru-tag-groups-scraper) | Danbooru's tag groups, which tell the restricted tags | MIT; the groups are Danbooru's wiki pages |
| [Lindera](https://github.com/lindera/lindera)'s IPADIC | The dictionary the readings are made with, used during a fetch and not kept | MIT; IPADIC under the notice in the archive |

A fetch downloads about 55 MB and takes some seconds on a fast line; the dictionary takes about
70 MB in the state directory. The sources come into `tags-fetch/` in the state directory, and the
new dictionary is written beside the one in use and takes its place only once it is whole. A
fetch that is stopped (`POST /api/tags/dictionary/cancel`), fails, or is cut off when the server
ends leaves the dictionary in use as it was, and the next fetch goes on from the sources already
fetched whole.

### Looking tags up

`GET /api/tags/suggest?q=` finds tags as they are typed:

- Romaji is read as the kana it stands for, in Hepburn or kunrei spelling (`shi` or `si`, `tsu` or
  `tu`, `fu` or `hu`, `ji` or `zi`, `sha` or `sya`, `n'` or `nn`), and a letter left at the end as
  each kana it can begin: `akag` finds 赤髪 (あかがみ).
- Kana of either kind finds the reading and the Japanese name, and kanji finds the Japanese name
  from its beginning or from inside.
- English finds the name and the aliases from their beginning or from one of their words (`hair`
  finds `long_hair`), with spaces, underscores and hyphens alike (`red hair`, `redhair`).

The candidates are ordered by post count, a tag found whole counting ten times its posts and one
found inside a Japanese name a tenth of them; a tag whose name is what was typed comes first,
before the prompt sets. Each is told as `kind: "tag"`. The readings are made
by a morphological analyser, so it often misreads the names of people and works; a word in
kanji that follows another is also found with its first kana voiced (rendaku), as in 赤髪.

### Restricted categories

While `IMAGE_DESK_RESTRICTED_CATEGORIES` is off, searches, lists, the category tree and entries
leave out every tag of the restricted groups that `tags.yaml` names among Danbooru's tag groups.
They show a tag whose type tells what it is: a character, a work, an artist, a tag about the
picture file, or the user's own. A general tag is judged by its slot in the taxonomy, by the
share of restricted tags among the general tags of the slot that a group holds:

- In a strict slot, where that share is `strict_share` (35% in `tags.yaml`) or more, only the
  general tags of the groups `cleared` for the slot are shown: groups chosen by their headings as
  plainly about something else, such as hair, eyes, ears, the face or wings. A strict slot no
  groups are cleared for shows none. With the sources pinned now the strict slots are the body
  (`appearance:anatomy`), underwear and the body's states (`pose:physiological`).
- In another slot, a tag another group holds is shown. A tag no group holds is shown when the
  share is below `restricted_share` (5%), and left out otherwise; a slot where fewer than 20 tags
  are held by a group, and the taxonomy's slot for the tags it could not place
  (`other:unclassified`), leave them out.

Whatever its type, groups or slot, a tag is also left out when its name holds a restricted
part: a word between underscores that `part_fewest` (5) or more general tags hold in their
names, of which `part_share` (half) or more are restricted. It catches the names that join a
restricted word to others, those of characters and works among them. As the tags of the slots
that are not strict are judged by their groups and their slot, a few restricted ones may be
shown all the same; add groups to `restricted`, or lower `strict_share` or `part_share`, to show
fewer. A change to these groups or shares makes another version of the dictionary, which the
page then offers to fetch. With the sources pinned now, 152,172 of the 171,768 tags are shown.
While the switch is on, every tag is shown.

### Overrides

`PUT /api/tags/overrides` keeps the user's own Japanese name, reading (in kana) and slot of a tag;
what is left out is the dictionary's. A Japanese name written in kana alone is its own reading.
The overrides are kept in the database of the desk, win over the dictionary in every search and
list, and stay when the dictionary is fetched again. A name the dictionary does not have adds a
tag of the user's own (`type` is `custom`), which a search ranks as a well-used tag.

## Launcher

`image-desk-launcher.exe` opens a window, with no console window beside it, and needs no
settings. It needs neither Git nor Python nor a compiler on the machine: it fetches what it
installs from where it is published, each file pinned to its version and checked against its
SHA-256.

The first time, with nothing installed yet:

1. Unpack the archive and open `image-desk-launcher.exe`, leaving `image-desk.exe` beside it.
2. Press **導入** under **ComfyUI**. While it installs (some minutes on a fast line), press
   **取得** on a model under **モデル**; Anima Turbo v1.2 (5.67 GB) is one of the smallest.
3. When both are done, press **まとめて起動** at the top. ComfyUI answers after some seconds.
4. When both lamps say 稼働中, press **ブラウザで開く** and draw a gacha on the page.

Until the page can be opened, the line under the lamps says what to do next.

The top of the window stays in view while the rest scrolls. It shows a lamp for ComfyUI and one
for the server, each with its state in words: 稼働中 (it answers, in green), 起動しています (started, not
answering yet), 応答なし (started, and it does not answer now), 異常終了 (it ended on its own) or 停止中.
The launcher asks both every two seconds, so a ComfyUI or a server started by another hand on the
same ports is lit as well. **まとめて起動** starts ComfyUI and the server, those of them not
started yet. It cannot be pressed while ComfyUI is not installed or is 要更新; when no model can
be drawn with yet, it starts them all the same. **ブラウザで開く** opens the page in the browser of
the system once both answer. Until then, a line under them says what stands in the way or comes
next: to install ComfyUI and fetch a model (a model can be fetched while ComfyUI installs), to
update ComfyUI, to press **まとめて起動**, or that both have to be 稼働中.

**ComfyUI** shows where ComfyUI stands: 未導入 (not installed), 要更新 (installed by an earlier
launcher with other versions), 導入中 (being installed), 停止中 (stopped), 起動しています (started, not
answering yet), 稼働中 (it answers), 異常終了 (it ended on its own, with its exit code and, when
it failed, the last error it wrote) or 削除中 (being removed). **導入** installs ComfyUI into the
install folder in ten stages, showing the stage, how much of each download has come and how
long the stage has taken.

1. [uv](https://github.com/astral-sh/uv) 0.12.10, a single executable that installs the rest
2. ComfyUI v0.47.1, from the source archive of its release
3. The custom node [ComfyUI-GGUF](https://github.com/molbal/ComfyUI-GGUF), which loads models kept
   as GGUF; it is pure Python
4. The custom node [Inpaint Crop and Stitch](https://github.com/lquesada/ComfyUI-Inpaint-CropAndStitch)
   (commit `6005efc`, GPL-3.0), whose `InpaintCropImproved` and `InpaintStitchImproved` the
   server's inpainting draws with; it is pure Python and needs no package beyond ComfyUI's
5. The custom node [ComfyUI-KSR-Unofficial](https://github.com/the-aSak/ComfyUI-KSR-Unofficial)
   (commit `d4d6038`, MIT), whose `KandinskySRModelLoader` and `KandinskySRUpscale` run the
   [upscale](#upscales-and-cutouts); it is pure Python and needs no package beyond ComfyUI's
6. image-desk's own node of the [cutout](#upscales-and-cutouts) (`image-desk-ben3`), carried in
   the launcher and written from it, so it is always of the launcher's version; it needs
   transformers and OpenCV
7. Python 3.12.14, a standalone build fetched by uv
8. A Python environment for ComfyUI
9. PyTorch 2.14.1 for CUDA 13.0, from the PyTorch index (an NVIDIA driver for CUDA 13.0 is
   needed to run it)
10. The packages ComfyUI and its custom nodes need

PyTorch and the packages are installed from locks that pin every package to its version and to
the SHA-256 of its files ([`crates/launcher/locks/`](crates/launcher/locks)), so an install made
months later gets the same files. It takes about 7 GB besides the models, and some minutes on a
fast line. A download of an archive that is cut off is asked again by itself, as a model's is
(see below), and the wait is told among the lines of the install. **停止** stops an
install; it goes on from the stage it stopped at when **続きから導入** is pressed, also after a
failure or after the launcher was closed. A newer launcher that installs other versions, or more
(such as a custom node pinned anew), shows 要更新, and **更新** does what changed or is new alone,
with what builds on it: a custom node that needs no package leaves the environment as it is. The
custom nodes of others are fetched from their publishers as ComfyUI is, not carried in the
launcher. **起動** starts ComfyUI on
this machine alone, at
`http://127.0.0.1:8188`, and **停止** stops it with every process it started. The window shows
the last lines the install or ComfyUI wrote out, and **ログを開く** opens the whole log, also the
one written before the launcher was opened. ComfyUI stops when the launcher is closed. The
install writes nothing outside the install folder.

**アンインストール** removes the program (ComfyUI, Python, its environment, uv and the record of
the install) after telling what goes and what stays, and asking. The models, ComfyUI's own data,
the logs, the launcher's settings, and the server's settings and data (the pictures and their
history) stay. It cannot be pressed while ComfyUI runs.

**サーバー** starts the server (`image-desk.exe` beside the launcher) and shows where it stands
as ComfyUI's group does: 停止中, 起動しています, 稼働中 (it answers), 停止しています or
異常終了, with why: a port taken by another program is named, with **設定** to choose another,
and otherwise the exit code with the last error the server wrote. A server executable that is not there is told with the path it
was looked for at. The server listens on this machine alone (`HOST=127.0.0.1`), so that Windows
asks nothing of its firewall, on port 5020, with the
[restricted categories](#restricted-categories) on, unless **設定** says otherwise. It is given neither `--config` nor `--state`: it reads the settings file the
launcher writes into and keeps the pictures in its own state directory, so they stay where they
are when the install folder changes. **停止** stops it, **ログを開く** opens `logs/server.log`, and
the window shows the last lines it wrote. The server stops when the launcher is closed.

A box of lines follows the new ones while it is scrolled to its end, also as the window is
resized; scrolled up to read, it stays where it is. The wheel over a box scrolls the box, and the page only once the box is at
its end. Every log the launcher writes (`launcher.log`, and `install.log`,
`comfyui.log`, `server.log` and `models.log` in `logs/`) is begun anew once it has grown past
1 MiB, the one before kept as `<name>.old.log`.

**モデル** lists the models of the catalogs by family, those that draw first and those that edit
pictures after them, their headings marked （加工）, and then their tools under
**道具（2 倍化・背景の切り抜き）**, each named with what it does; a tool is fetched, stopped and
removed as a model is. Each shows 未導入 (not there), 取得中 (being
fetched, with the file, how much of it has come and how fast), 取得待ち (waiting for the one
before it) or 導入済み (installed), with the size of all its files and the free space fetching it
takes, which leaves out the files it shares with models already there. The free space left in the
install folder is shown above the list. **取得** fetches every file of a model (the model itself,
its text encoder, VAE, LoRA and tiny autoencoder) from where it is published, into `models/` at
its path in the catalog. ComfyUI need not be installed or running. One file comes at a time;
models asked for meanwhile wait their turn. A model that does not fit in the free space, counting
what those before it still take, is not begun, and the window says how much is missing.

Each file comes into a `.part` file beside its place and takes its place only once its size and
SHA-256 match the catalog; a file that does not match is not kept. **中止** stops a fetch and keeps
what came, and **続きから取得** goes on from there, also after a failure or after the launcher was
closed; the window shows how much of the `.part` file has been read to check it. The rest is asked
of the publisher by range, through its redirects (Hugging Face hands the file on to its CDN). When
the connection fails, is cut off or stalls, or the publisher fails for a moment (HTTP 5xx), the
launcher asks again by itself after 2, 4, 8, 16 and 30 seconds, going on from what came, and says
when; it gives up after five tries in a row that bring nothing more, keeping what came. A
refusal of the publisher (such as a login it asks for, or no such file), a file that does not
match, or one that cannot be written stops the fetch at once. The model then says in a few words
which file failed and why, and **ログを開く** under it opens `logs/models.log`, which has every
fetch with the addresses, the checksums and the bytes. A file once checked is marked with its
size and time of last change, so the window knows it again without reading it whole; a file found
in its place unmarked is checked before it is fetched over.

**削除** removes a model after telling which of its files go and which stay: a file another model
needs stays (one that can be drawn with, one asked for and partly fetched, or one being
fetched), with the names of those models.

**追加カタログ** adds catalogs of the form of [`catalog.yaml`](catalog.yaml) to the built-in one, by
their address (`https://`, or `http://` to this machine alone) or the path of a file, typed or pasted into the field or
chosen with **ファイルを選ぶ…**. Their models join the list. A catalog that cannot be read, is not a
catalog or clashes with another is shown with a short reason, and **ログを開く** under it opens
`logs/models.log`, which has the error in full; the others are listed all the same. The added
catalogs are kept in the settings file and read again at every start. Of a catalog on the web, a
copy of what was read last is kept in `catalogs/` beside the settings file: while it is read
again, or when it cannot be, its models are listed from the copy, saying so.

**削除** of a catalog takes it out of the list, except while a model is being fetched. When files
of its models are in `models/`, it first tells which of them would go and which stay because
another model needs them, and asks: **ファイルも消して外す**, **カタログだけ外す** (the files stay)
or **やめる**. Its copy goes with it.

The launcher keeps four settings of the server in the server's [settings file](#files), so that
the server, started by hand as well, draws with what the launcher set up: `comfyui`, the address
of the ComfyUI it manages (`http://127.0.0.1:8188`, or the port of `comfyui_port`); `catalogs`,
the catalogs it lists; `comfyui_models`, the `models` folder of the install folder, which the
server puts the [LoRAs](#loras) it installs into; and `llm`, the LLM of **設定** (none when none
is set there, which takes away an `llm` written into the file by hand; its `timeout` is left to
the server's default). A file is told by its path, and a catalog of the web by the copy the
launcher keeps of it, so that the server starts with the same models without the web; one never
read yet is left out. The launcher writes them as it opens and whenever they change
(`comfyui_models` follows the install folder),
keeps the other settings of the file, and leaves the file as it is when it says them already. A
file it cannot read is not changed: the window says why, with its path, and writes it once it is
set right and something changes.

Under the lamps, the top says the launcher's version and whether a newer release of image-desk
is published, looked up as the window opens and with **更新を確認**. The latest release is told by
where the repository's `/releases/latest` page sends to, not by GitHub's API, whose 60 requests
an hour without a token are counted for every machine behind one address. A lookup that fails
(no connection, a refusal) is told quietly beside the version, with why, and stands in the way
of nothing.

**更新** takes the newer release, the launcher and the server together, so that they are always
of one version (the catalog and the pins of ComfyUI built into them come with it):

1. The archive for the system (`image-desk-windows-x86_64.zip`) is fetched into `update/` of the
   install folder, going on from what came before and asked again by itself when it is cut off,
   as a model's file is, and checked against the SHA-256 published beside it (`.sha256`).
   **中止** stops it.
2. Its server and launcher are unpacked into `image-desk-update\` beside the running ones, and
   each is asked its version. An archive that does not check, lacks one of them or holds another
   version takes no place, and the top says why.
3. ComfyUI and the server are stopped, if they run.
4. The server is put aside as `image-desk.exe.old` and the new one put in its place, then the
   launcher likewise (a running executable cannot be written over on Windows, but can be
   renamed).
5. The new launcher starts and this one ends. It removes what was put aside, starts again what
   ran before, and says that it was updated.

Each step of 4 is written to `update/record.yaml` once done. When an update is cut off (a
failure, the launcher ended, the power gone), the next start mends it: the new launcher finishes
the steps left, and the old one takes back those done, so the launcher and the server start in
one version, the old or the new. An update cannot be begun while ComfyUI is installed or removed
or a model is fetched. The archive of the releases for Linux holds the server alone: the Linux
launcher, which is built for trying the desk out, says it found no launcher in it. To try an
update made on this machine, `IMAGE_DESK_UPDATE_FROM` names another place to look for releases,
laid out as the repository's pages are, to a launcher built with debug assertions (`cargo build`
without `--release`); a release build looks in the repository whatever it names, and logs that
it did.

**設定** in the top opens the settings in place of the page, and pressed again goes back. Its
first group, **サーバーの起動**, says how the server and ComfyUI are started:

- **成人向けカテゴリの辞書** turns the [restricted categories](#restricted-categories) on (the
  default) or off.
- **サーバーのポート** (5020) and **ComfyUI のポート** (8188), each from 1 to 65535 and not the same.
  A port another program takes is told as the server or ComfyUI starts.
- **サーバーの待ち受け先**: **この PC だけ** (`127.0.0.1`, the default) or **家の中の機器からも開く**
  (every interface), which tells that Windows asks for leave through its firewall and that the
  server has no login, so that it is for the home's LAN alone, and the address the other
  machines open it at (this machine's address and the port). **ブラウザで開く** still opens it at
  `127.0.0.1`, and ComfyUI listens on this machine alone either way.
- **LLM の接続先**: the address of an API like OpenAI's that
  [converts prompts](#converting-prompts) between tags and words, empty (the default) for none,
  and once one is typed, the name of its model and its key, both if it needs them. The key is
  shown as dots and not copied, and the launcher writes it into no log; it is kept as written in
  `launcher.yaml` and in the server's settings file, which the server reads it from.

**保存** checks each field and says beside it what is wrong; nothing is kept until all of them
check. **元に戻す** puts back what is kept. What is kept is used from the next start of the server
or ComfyUI: while one of them runs otherwise than the settings now say (other values than it
was started with, or than its settings file told as the server read it), the settings and its
group say that a restart brings them in, and **再起動** stops it and starts it again. A user who changes nothing
starts both with **まとめて起動** as before.

In the settings too, **インストール先** is the install folder, where ComfyUI, the models and the
server are placed.
**変更…** opens the folder picker of Windows to choose another folder, for example on a drive
with more free space, and **既定に戻す** puts the default back. A folder is taken only if the
launcher can write in it. The folder cannot be changed while ComfyUI is being installed or runs,
or while a model is being fetched.
Changing it moves nothing: the window shows how far ComfyUI is installed in the folder chosen.

The theme of the window, the last group of the settings, follows Windows (自動), or is light or
dark as chosen.

| | Windows | Linux |
| --- | --- | --- |
| Settings file | `%APPDATA%\image-desk\launcher.yaml` | `$XDG_CONFIG_HOME/image-desk/launcher.yaml` (default `~/.config/image-desk/launcher.yaml`) |
| Default install folder | `%LOCALAPPDATA%\image-desk` | `$XDG_DATA_HOME/image-desk` (default `~/.local/share/image-desk`) |
| Log of the launcher | `%LOCALAPPDATA%\image-desk\launcher.log` | `$XDG_STATE_HOME/image-desk/launcher.log` (default `~/.local/state/image-desk/launcher.log`) |

The launcher writes its settings file whenever a choice changes. A missing file means the
defaults. A file it cannot read is reported in the window, which opens with the defaults and
replaces the file on the next change. A setting the launcher does not know (one an earlier
launcher wrote) is passed over, and left out when the file is written again.

```yaml
theme: dark                   # auto when not set
install_folder: D:\image-desk # the default when not set
comfyui_port: 8190            # 8188 when not set
catalogs:                     # the catalogs added in the window, in their order
  - https://example.com/models.yaml
  - D:\catalogs\more.yaml
server_port: 5021             # 5020 when not set
restricted_categories: false  # true when not set
open_to_lan: true             # false (this machine alone) when not set
llm:                          # none when not set
  url: http://192.168.1.10:8000/v1
  model: sample               # both as the LLM needs them
  api_key: secret             #   (kept as written)
```

The install folder holds the following. The program is kept apart from what is the user's, so
that it can be replaced or removed without touching the models.

```text
models/                    # the models, a file of a catalog at its path in it
  .marks/                  #   a mark for each file checked, and for each model asked for
comfyui-data/              # ComfyUI's user folder (settings, workflows, database),
                           #   input, output, temp and previews
logs/                      # install.log, comfyui.log, server.log and models.log
update/                    # an update being fetched, and the record of its steps
comfyui/                   # the program: ComfyUI, replaced whole when it changes
  custom_nodes/ComfyUI-GGUF/
  custom_nodes/ComfyUI-Inpaint-CropAndStitch/
python/                    #   the Python uv fetched
venv/                      #   the environment ComfyUI runs in
tools/                     #   uv
setup/                     #   a mark for each stage done, naming what it was done with
extra_model_paths.yaml     #   written as ComfyUI starts: it reads the models from models/
```

`cache/` and `downloads/` hold what is fetched while an install goes on, and are removed once it
is done. The launcher's own log also records any crash of the launcher; on Windows a crash is
shown in a message box as well.

On Windows the default install folder, `%LOCALAPPDATA%\image-desk`, is also the state directory
of the server and the folder of the launcher's log, so the three share it without sharing a
name:

```text
%LOCALAPPDATA%\image-desk\
  models\ comfyui-data\ logs\ comfyui\ python\ venv\ tools\ setup\ ...   # the launcher's install
  launcher.log, launcher.old.log                                        # the launcher's log
  image-desk.sqlite3, pictures\, inbox\, tags.sqlite3, tags-fetch\       # the server's state
```

## Models

The models the server offers come from catalogs. [`catalog.yaml`](catalog.yaml) is built into the
executable, and the `catalogs` setting adds more of the same form, read once at start. The
launcher of the same release has the same catalog built in, and fetches the files of its models. A catalog
that cannot be read or is not valid stops the start with its file or address named.

A catalog lists the files the models need under `files:`, each by its path inside the `models/`
folder of ComfyUI, with the address it is downloaded from (`https://`, or `http://` to this
machine alone: what comes from the web comes over https), its SHA-256, its size and its role
(`model`, `text_encoder`, `vae`, `lora` or `taesd`). Each entry of `models:` names a family
(`sdxl`, `anima`, `krea2` or `moss-image`, which draw gachas, or `minimax-h3-image`,
`p-h3-image` or `qwen-image-2.1`, which [edit pictures](#edits)), the files it loads
(`optional: true` for one it can do without, `strength` for a LoRA), the recommended settings of
a finished picture, and the share of their steps a quick draft runs (gacha `cut`). Each entry of
`tools:` ([Upscales and cutouts](#upscales-and-cutouts)) names its `kind` (`kandinsky-imagesr`
or `ben3`) and the files it loads, every one of them: one model file, in the folder its node
loads it from (`diffusion_models/`, or `ben3/`, a folder of the models of tools alone), and for
`kandinsky-imagesr` a VAE. No model and no other tool has the id of a tool. A model that
edits pictures has no `gacha`, and may write down the noise levels it is sampled along
(`sigmas`, falling to 0) in place of the steps of its scheduler; one of `p-h3-image` must. The comments at the top of `catalog.yaml`
describe the form in full. Two catalogs that list the same id of a model or a tool, or different
files at the same path, stop the start.

A quick draft and the finished picture of the same seed are one picture: the draft runs the
first part of the very schedule of the finished picture and shows the model's estimate of the
finished picture at that point, decoded by the tiny autoencoder (`taesd`) of the family when
ComfyUI has it. A distilled model is drafted the same way, from a larger share of its few steps.
Both pictures are only shown by ComfyUI (`PreviewImage`), so they land among its temporary files
and not in its `output/` folder; the desk fetches them (`GET /view`). A draft is shrunk to a long
side of 384 pixels inside the graph before it is shown, and the desk keeps it as WebP; a
finished picture is kept as the PNG ComfyUI made, at full size.

A model can be chosen when ComfyUI lists every file it cannot do without. The server asks the
loader nodes of ComfyUI for the files of their folders (`GET /object_info/{node}`), so it
compares the names of the files, not their contents. Models whose files are missing stay in the
list but cannot be chosen, and the page lists the missing files. The built-in catalog carries no
model that its distributor presents as adult or uncensored.

The [`image-desk-catalog`](crates/catalog) crate reads and checks catalogs. It has no network or
file access, so other programs can share it.

## Build from source

You need Rust 1.96.0 (the checked-in `rust-toolchain.toml` selects it through `rustup`) and
Node.js 24 with npm. The page is built first, because the executable embeds it.

```sh
npm --prefix client ci
npm --prefix client run build
cargo build --locked --release
```

The executable is `target/release/image-desk` (`image-desk.exe` on Windows). It needs no other
files at run time.

The launcher is drawn with [GPUI](https://www.gpui.rs/) and needs no WebView. Build it with
`cargo build --locked --release -p image-desk-launcher`; the executable is
`target/release/image-desk-launcher.exe` on Windows. It also builds and runs on Linux, where it
needs the development files of libxcb, libxkbcommon and libxkbcommon-x11 to build, and an X11 or
Wayland session to run.

The versions the launcher installs are pinned in
[`crates/launcher/src/comfyui/pins.rs`](crates/launcher/src/comfyui/pins.rs). When ComfyUI, a
custom node or PyTorch is pinned anew, make the locks again with
`cargo run -p image-desk-launcher --example lock`, which needs [uv](https://github.com/astral-sh/uv)
on the PATH. The tests check that each lock names the pins it was made from. A custom node that
needs no package (no `requirements.txt`) is pinned with `requirements: false` and takes no part
in the lock.

For development, run the server with `cargo run` and the page with hot reloading with
`npm --prefix client run dev`, then open <http://127.0.0.1:5173>. Vite passes `/api` on to the
server on port 5020.

## Verify changes

```sh
bin/verify          # every stage
bin/verify quick    # the stages that need neither the real executable nor a browser
bin/verify --force  # also the stages that passed on the same files before
```

`bin/verify` runs the formatters and linters of both languages, the type check of the page,
`designmd lint` on [`DESIGN.md`](DESIGN.md), the unit tests, the jsdom tests of the page
(`client/src/**/*.test.ts`), the Rust integration tests, and the tests of the
[node of the cutout](#upscales-and-cutouts) with Python's `unittest` (those that need PyTorch are
skipped where `python3` has none; ComfyUI's Python runs them all). Stages that do not wait for each
other run side by side, and a stage is not run again on files it passed on. The logs of the
stages are in `target/verify/`; a stage that failed tells on its line the tests that failed (or
the last line of its log), under it where each panicked and what it saw, and then the end of its
log. Run it before every commit: GitHub
Actions does not run these checks.

Two scripts keep it quick. [`bin/page-build`](bin/page-build) builds the page as `npm run build`
does, but leaves each file of `client/dist` whose bytes did not change as it is, so that the
server, which holds the page, is not built again for a page built the same.
[`bin/tests`](bin/tests) runs the integration tests and the doc tests as
`cargo test --workspace --no-fail-fast` does (the unit tests run in a stage of their own), but
the test binaries a few at a time beside each other, the page tests first, and tells each
binary's output once it ends.

The integration tests start the real executable. [`tests/page.rs`](tests/page.rs) measures the
page in Chrome for Testing's headless shell, driven through its `chromedriver` over WebDriver,
one test after another. [`bin/browser`](bin/browser) downloads both programs of a pinned version,
checked against pinned SHA-256 sums, into `${XDG_CACHE_HOME:-~/.cache}/chrome-for-testing/` on
first use. The browser tests need Linux on x86-64 and Python 3.

The tests of the launcher's window run in GPUI's test platform, with no display. To look at the
window as GPUI draws it, run the following on Linux. It lays the window out with the real text
system, draws it in the dark and light themes, at its smallest size and tall enough for the whole
page with the real renderer (Vulkan or OpenGL), and writes the pictures as PNG files into the
folder given.

```sh
cargo run -p image-desk-launcher --example screenshot -- /tmp/launcher-pictures
```

## Releases

Pushing a tag `vX.Y.Z` that matches the version in `Cargo.toml` (`[workspace.package]`, shared by
the server and the launcher) runs [`.github/workflows/release.yml`](.github/workflows/release.yml).
It builds the server on Linux and on Windows and the launcher on Windows, checks that each
executable reports the tag's version, and publishes both archives with their `.sha256` files on
a GitHub Release.

## Repository layout

```text
.
├── .github/workflows/  # Release builds for Linux and Windows
├── bin/                # bin/verify, the page build and the test runner it uses, and the download of the browser for the page tests
├── client/             # The page: Svelte 5, Vite, jsdom tests and the npm lockfile
├── crates/catalog/     # The model catalog: the built-in one, its types, reading and checking
├── crates/config/      # The settings file of the server, read by it and written by the launcher
├── crates/launcher/    # The launcher: its GPUI window, settings, the install of ComfyUI, the
│                       #   download of the models and the start of the server
├── crates/nodes/       # The files of the ComfyUI node of the cutout, built in for an installer
├── crates/paths/       # Where the server and the launcher keep their files on each system
├── nodes/              # The ComfyUI node of the cutout (image-desk-ben3) and its tests
├── src/                # The server: HTTP routes, the queue and its worker, settings, database,
│                       #   the edits, the tag dictionary (src/tags/), the LoRAs (src/loras/)
├── tests/              # Integration tests against the real executable
├── Cargo.toml          # The server package and the Cargo workspace
├── catalog.yaml        # The built-in model catalog
├── tags.yaml           # The pinned sources of the tag dictionary and its restricted groups
└── DESIGN.md           # The design rules of the page and the launcher
```

The repository is a Cargo workspace whose root package is the server. Crates shared with other
programs join it under `crates/`.

## License

[MIT](LICENSE). The ComfyUI node of the cutout follows BEN3's architecture, which its model card
releases under the MIT License, "subject to applicable third-party licensing terms": both
notices are in [its folder](nodes/image-desk-ben3/LICENSE). The model file it
loads (`ben3.pth`, fetched from BEN3's page under its terms) holds the whole state of BEN3's
DINOv3 encoder.
