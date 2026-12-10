Корпуса для тестов ядра (веха M1). См. portal/testing.html.

- `chat/ru.txt`, `chat/uk.txt`, `chat/en.txt` — короткие сообщения переписки, по одному в строке
  (ADR-034). Написаны для проверки «как в жизни» и не взяты из чужой переписки. На них стоят
  ворота CI (`crates/sim/tests/stream.rs`). Прогон с таблицей:
  `cargo run --release -p ls-sim --bin stream -- tests/corpora/chat`.
  На них же стоят ворота определения языка видимого текста (`crates/sim/tests/langdetect.rs`).
  Прогон с таблицами: `cargo run --release -p ls-sim --bin langdetect -- tests/corpora/chat`.
- `slang/ru.txt`, `slang/uk.txt`, `slang/en.txt` — сообщения со сленгом и сокращениями («спс»,
  «дяк», `idk`), по одному в строке. Написаны для проекта, не взяты из чужой переписки. На них
  и на словах с опечатками стоят ворота CI (`crates/sim/tests/slang.rs`). Прогон с таблицей:
  `cargo run --release -p ls-sim --bin stream -- tests/corpora/slang`.
- Опечатки в тексты не записаны: их делает генератор `ls_sim::typos` (одна опечатка в каждом
  слове от четырёх букв: пропуск, лишняя буква, соседняя клавиша, перестановка). Прогон с
  таблицей «без опечаток и с опечаткой»:
  `cargo run --release -p ls-sim --example typos -- tests/corpora/chat tests/corpora/slang`.
- Большие тексты (Universal Dependencies) в репозиторий не входят: у украинского корпуса
  лицензия без коммерческого использования. Как их получить — portal/testing.html.
