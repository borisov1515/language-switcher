Корпуса для тестов ядра (веха M1). См. portal/testing.html.

- `chat/ru.txt`, `chat/uk.txt`, `chat/en.txt` — короткие сообщения переписки, по одному в строке
  (ADR-034). Написаны для проверки «как в жизни» и не взяты из чужой переписки. На них стоят
  ворота CI (`crates/sim/tests/stream.rs`). Прогон с таблицей:
  `cargo run --release -p ls-sim --bin stream -- tests/corpora/chat`.
  На них же стоят ворота определения языка видимого текста (`crates/sim/tests/langdetect.rs`).
  Прогон с таблицами: `cargo run --release -p ls-sim --bin langdetect -- tests/corpora/chat`.
- Большие тексты (Universal Dependencies) в репозиторий не входят: у украинского корпуса
  лицензия без коммерческого использования. Как их получить — portal/testing.html.
