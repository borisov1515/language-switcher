#!/usr/bin/env python3
"""Готовит словари для crates/langdata из списков частот FrequencyWords (hermitdave, 2018,
по субтитрам OpenSubtitles; данные CC-BY-SA 4.0).

Использование: python3 -I tools/langdata/prepare.py <папка с ru_50k.txt uk_50k.txt en_50k.txt> <выходная папка>
Результат: <out>/{ru,uk,en}.tsv — «слово<TAB>счёт», по убыванию частоты.
"""
import re
import sys
from pathlib import Path

ALPHABET = {
    "ru": re.compile(r"^[а-яё]+(?:-[а-яё]+)?$"),
    "uk": re.compile(r"^[а-щьюяєіїґ]+(?:['’][а-щьюяєіїґ]+)*$"),
    "en": re.compile(r"^[a-z]+(?:'[a-z]+)?$"),
}
UK_ONLY = set("іїєґ")
MIN_COUNT = {"ru": 20, "uk": 10, "en": 20}
MAX_WORDS = 50000


def load(path, lang):
    out = []
    for line in Path(path).read_text(encoding="utf-8").splitlines():
        parts = line.split()
        if len(parts) != 2 or not parts[1].isdigit():
            continue
        w, c = parts[0].lower().replace("’", "'"), int(parts[1])
        if c < MIN_COUNT[lang] or not ALPHABET[lang].match(w):
            continue
        if "-" in w:  # составные слова обрабатываются отдельным правилом позже
            continue
        out.append((w, c))
    return out


def main(src, dst):
    src, dst = Path(src), Path(dst)
    dst.mkdir(parents=True, exist_ok=True)
    data = {l: load(src / f"{l}_50k.txt", l) for l in ("ru", "uk", "en")}
    # В украинских субтитрах много русских слов без «і ї є ґ»: убираем слово, если в русском
    # списке оно заметно частотнее.
    ru_tot = sum(c for _, c in data["ru"])
    uk_tot = sum(c for _, c in data["uk"])
    ru_rel = {w: c / ru_tot for w, c in data["ru"]}
    kept = []
    for w, c in data["uk"]:
        r = ru_rel.get(w)
        if r is not None and not (set(w) & UK_ONLY) and r >= 0.3 * (c / uk_tot):
            continue
        kept.append((w, c))
    data["uk"] = kept
    for l, rows in data.items():
        rows = sorted(rows, key=lambda x: -x[1])[:MAX_WORDS]
        (dst / f"{l}.tsv").write_text(
            "".join(f"{w}\t{c}\n" for w, c in rows), encoding="utf-8"
        )
        print(l, len(rows))


if __name__ == "__main__":
    main(sys.argv[1], sys.argv[2])
