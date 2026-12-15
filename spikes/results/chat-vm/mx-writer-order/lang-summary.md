### Writer: язык после щелчка и после Alt+Tab из Блокнота (12 опытов)

| Опыт | Документ | Запуск Writer | Элементов / фокус после щелчка | Щелчок: раскладка до → через 1 с | context после щелчка | Alt+Tab: раскладка до → через 1 с | context после Alt+Tab |
|---|---|---|---|---|---|---|---|
| a4-ru-a~splash-1 | w4-ru.odt | --norestore | 193 / 50025 | en → **ru** верно | moved/switch/field/ru/k50025/t1073741824 PARAGRAPH/30 мс | en → **ru** верно | entered/not_text///k50033/t33554432/5 мс; entered/switch/field/ru/k50025/t1073741824 PARAGRAPH/23 мс |
| a4-ru-a~splash-2 | w4-ru.odt | --norestore | 178 / 50025 | en → **ru** верно | moved/switch/field/ru/k50025/t1073741824 PARAGRAPH/20 мс | en → **ru** верно | entered/switch/field/ru/k50025/t1073741824 PARAGRAPH/20 мс |
| a4-ru-a~splash-3 | w4-ru.odt | --norestore | 178 / 50025 | en → **ru** верно | moved/switch/field/ru/k50025/t1073741824 PARAGRAPH/19 мс | en → **ru** верно | entered/switch/field/ru/k50025/t1073741824 PARAGRAPH/20 мс |
| a4-ru-a-1 | w4-ru.odt | --norestore --nologo | 178 / 50025 | en → **ru** верно | moved/switch/field/ru/k50025/t1073741824 PARAGRAPH/19 мс | en → **ru** верно | entered/switch/field/ru/k50025/t1073741824 PARAGRAPH/20 мс |
| a4-ru-a-2 | w4-ru.odt | --norestore --nologo | 178 / 50025 | en → **ru** верно | moved/switch/field/ru/k50025/t1073741824 PARAGRAPH/20 мс | en → **ru** верно | entered/switch/field/ru/k50025/t1073741824 PARAGRAPH/20 мс |
| a4-ru-a-3 | w4-ru.odt | --norestore --nologo | 178 / 50025 | en → **ru** верно | moved/switch/field/ru/k50025/t1073741824 PARAGRAPH/18 мс | en → **ru** верно | entered/switch/field/ru/k50025/t1073741824 PARAGRAPH/19 мс |
| a4-en-a~splash-1 | w4-en.odt | --norestore | 178 / 50025 | ru → **en** верно | moved/switch/field/en/k50025/t1073741824 PARAGRAPH/20 мс | ru → **en** верно | entered/switch/field/en/k50025/t1073741824 PARAGRAPH/20 мс |
| a4-en-a~splash-2 | w4-en.odt | --norestore | 178 / 50025 | ru → **en** верно | moved/switch/field/en/k50025/t1073741824 PARAGRAPH/19 мс | ru → **en** верно | entered/switch/field/en/k50025/t1073741824 PARAGRAPH/21 мс |
| a4-en-a~splash-3 | w4-en.odt | --norestore | 178 / 50025 | ru → **en** верно | moved/switch/field/en/k50025/t1073741824 PARAGRAPH/19 мс | ru → **en** верно | entered/switch/field/en/k50025/t1073741824 PARAGRAPH/19 мс |
| a4-en-a-1 | w4-en.odt | --norestore --nologo | 178 / 50025 | ru → **en** верно | moved/switch/field/en/k50025/t1073741824 PARAGRAPH/19 мс | ru → **en** верно | entered/switch/field/en/k50025/t1073741824 PARAGRAPH/19 мс |
| a4-en-a-2 | w4-en.odt | --norestore --nologo | 178 / 50025 | ru → **en** верно | moved/switch/field/en/k50025/t1073741824 PARAGRAPH/19 мс | ru → **en** верно | entered/switch/field/en/k50025/t1073741824 PARAGRAPH/19 мс |
| a4-en-a-3 | w4-en.odt | --norestore --nologo | 178 / 50025 | ru → **en** верно | moved/switch/field/en/k50025/t1073741824 PARAGRAPH/19 мс | ru → **en** верно | entered/switch/field/en/k50025/t1073741824 PARAGRAPH/20 мс |

Итог: после щелчка верная раскладка в 12 из 12, после Alt+Tab в 12 из 12.
Раскладка — по переднему окну (ls-spike fg, независимо от программы); context — строки журнала программы (--diag-log) между действием и замером; бит PARAGRAPH = 1<<30 (абзац Writer прочитан через LegacyIAccessible).
