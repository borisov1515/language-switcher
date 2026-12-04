# Данные словарей

`{ru,uk,en}.fst` — словарь «слово → частота на миллиард слов» в формате FST (ADR-007).
`{ru,uk,en}.ngram` — символьная триграммная модель того же словаря.

Размеры: RU 400 000 словоформ, UA 360 000, EN 250 000.

Источники и лицензия — в `NOTICE.md` в корне репозитория (ADR-023): субтитры OpenSubtitles через
FrequencyWords и Википедия через wikipedia-word-frequency, обе — CC BY-SA 4.0. Эти файлы
распространяются на тех же условиях.

Сборка заново:

```
# списки частот положить в одну папку под именами
#   ru_full.txt uk_full.txt en_full.txt   (FrequencyWords, content/2018/<язык>/<язык>_full.txt)
#   ru_wiki.txt uk_wiki.txt en_wiki.txt   (wikipedia-word-frequency, results/<язык>wiki-<дата>.txt)
cargo run --release -p ls-langdata --bin build-dicts -- <папка> crates/langdata/data
cargo run --release -p ls-sim --bin metrics -- <папка с текстами>   # и опубликовать метрики
```
