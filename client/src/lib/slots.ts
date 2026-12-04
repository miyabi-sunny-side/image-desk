// The Japanese names of the categories and slots of the tag dictionary, in one place: the list
// of the candidates and the list of the categories tell a slot by them. The ids are those of the
// taxonomy the dictionary is made from (`GET /api/tags/categories`).

const CATEGORIES: Record<string, string> = {
  appearance: "外見",
  clothing: "服装",
  equipment: "持ち物",
  pose: "ポーズ",
  scenery: "背景",
  creature: "生き物",
  other: "その他",
};

const SLOTS: Record<string, string> = {
  "appearance:anatomy": "体",
  "appearance:demographics": "人物",
  "appearance:eyes": "目",
  "appearance:hair": "髪",
  "clothing:accents": "装飾",
  "clothing:bottom": "下衣",
  "clothing:eyewear": "眼鏡",
  "clothing:footwear": "靴",
  "clothing:headwear": "頭",
  "clothing:legwear": "脚",
  "clothing:outfit": "服",
  "clothing:top": "上衣",
  "clothing:underwear": "下着",
  "equipment:handheld": "手持ち",
  "equipment:weapon": "武器",
  "pose:camera": "構図",
  "pose:combat": "戦い",
  "pose:expression": "表情",
  "pose:gesture": "身ぶり",
  "pose:interaction": "やりとり",
  "pose:kinetic": "動き",
  "pose:physiological": "体の様子",
  "pose:posture": "姿勢",
  "scenery:atmosphere": "雰囲気",
  "scenery:props": "小物",
  "scenery:setting": "場所",
  "creature:animal": "動物",
  "other:artist": "作家",
  "other:character": "キャラクター",
  "other:copyright": "作品",
  "other:layout": "レイアウト",
  "other:meta": "メタ",
  "other:style": "画風",
  "other:unclassified": "未分類",
};

/** The name of the category `id`, else `id` itself. */
export function categoryName(id: string): string {
  return CATEGORIES[id] ?? id;
}

/** The short name of the slot `id` (`category:slot`), else the slot's own word. */
export function slotName(id: string): string {
  return SLOTS[id] ?? id.split(":").at(-1) ?? id;
}
