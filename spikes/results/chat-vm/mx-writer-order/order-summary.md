# Writer и порядок запуска: сводка опытов

| Опыт | Программа | Вызов | До щелчка: элементов, документ, фокус | После щелчка: элементов, документ, абзацев, фокус |
|---|---|---|---|---|
| a-1 (пробный прогон) | before Writer | none | — | 7, 0, 0, 50032 |
| a-2 (пробный прогон) | before Writer | none | — | 7, 0, 0, 50032 |
| a-3 (пробный прогон) | before Writer | none | — | 7, 0, 0, 50032 |
| n-1 (пробный прогон) | none | none | — | 178, 1, 45, 50032 |
| n-2 (пробный прогон) | none | none | — | 178, 1, 45, 50032 |
| n-3 (пробный прогон) | none | none | — | 178, 1, 45, 50032 |
| d-winevent-focus-1 | none | winevent-focus | 7, 0, 50032 | 7, 0, 0, 50032 |
| d-winevent-focus-2 | none | winevent-focus | 7, 0, 50032 | 7, 0, 0, 50032 |
| d-winevent-focus-3 | none | winevent-focus | 7, 0, 50032 | 7, 0, 0, 50032 |
| d-focus-1 | none | focus | 7, 0, 50032 | 7, 0, 0, 50032 |
| d-focus-2 | none | focus | 7, 0, 50032 | 7, 0, 0, 50032 |
| d-focus-3 | none | focus | 7, 0, 50032 | 7, 0, 0, 50032 |
| d-probe-1 | none | probe | 7, 0, 50032 | 7, 0, 0, 50032 |
| d-probe-2 | none | probe | 7, 0, 50032 | 7, 0, 0, 50032 |
| d-probe-3 | none | probe | 7, 0, 50032 | 7, 0, 0, 50032 |
| d-winevent-1 | none | winevent | 178, 1, 50032 | 178, 1, 45, 50025 |
| d-winevent-2 | none | winevent | 178, 1, 50032 | 178, 1, 45, 50025 |
| d-winevent-3 | none | winevent | 178, 1, 50032 | 178, 1, 45, 50025 |
| b-1 | before Writer (chat_language=False paused=False) | none | 7, 0, 50032 | 7, 0, 0, 50032 |
| b-2 | before Writer (chat_language=False paused=False) | none | 7, 0, 50032 | 7, 0, 0, 50032 |
| b-3 | before Writer (chat_language=False paused=False) | none | 7, 0, 50032 | 7, 0, 0, 50032 |
| c-1 | before Writer (chat_language=True paused=True) | none | 7, 0, 50032 | 7, 0, 0, 50032 |
| c-2 | before Writer (chat_language=True paused=True) | none | 7, 0, 50032 | 7, 0, 0, 50032 |
| c-3 | before Writer (chat_language=True paused=True) | none | 7, 0, 50032 | 7, 0, 0, 50032 |
| e-1 | after Writer (12 s) | none | 178, 1, 50032 | 178, 1, 45, 50025 |
| e-2 | after Writer (12 s) | none | 178, 1, 50032 | 178, 1, 45, 50025 |
| e-3 | after Writer (12 s) | none | 178, 1, 50032 | 178, 1, 45, 50025 |
| n-1 | none | none | 178, 1, 50032 | 178, 1, 45, 50025 |
| n-2 | none | none | 178, 1, 50032 | 178, 1, 45, 50025 |
| n-3 | none | none | 178, 1, 50032 | 178, 1, 45, 50025 |
| d-client-1 | none | client | 7, 0, 50032 | 7, 0, 0, 50032 |
| d-client-2 | none | client | 7, 0, 50032 | 7, 0, 0, 50032 |
| d-client-3 | none | client | 7, 0, 50032 | 7, 0, 0, 50032 |
| d-caret-1 | none | caret | 7, 0, 50032 | 7, 0, 0, 50032 |
| d-caret-2 | none | caret | 7, 0, 50032 | 7, 0, 0, 50032 |
| d-caret-3 | none | caret | 7, 0, 50032 | 7, 0, 0, 50032 |
| d-findall-1 | none | findall | 7, 0, 50032 | 7, 0, 0, 50032 |
| d-findall-2 | none | findall | 7, 0, 50032 | 7, 0, 0, 50032 |
| d-findall-3 | none | findall | 7, 0, 50032 | 7, 0, 0, 50032 |
| d-focus+250-1 | none | focus через 250 мс | 178, 1, 50025 | 178, 1, 45, 50032 |
| d-focus+250-2 | none | focus через 250 мс | 178, 1, 50025 | 178, 1, 45, 50032 |
| d-focus+250-3 | none | focus через 250 мс | 178, 1, 50025 | 178, 1, 45, 50032 |
| d-focus+1000-1 | none | focus через 1000 мс | 178, 1, 50032 | 178, 1, 45, 50025 |
| d-focus+1000-2 | none | focus через 1000 мс | 178, 1, 50032 | 178, 1, 45, 50025 |
| d-focus+1000-3 | none | focus через 1000 мс | 178, 1, 50032 | 178, 1, 45, 50025 |
| d-focus+3000-1 | none | focus через 3000 мс | 178, 1, 50032 | 178, 1, 45, 50025 |
| d-focus+3000-2 | none | focus через 3000 мс | 178, 1, 50032 | 178, 1, 45, 50025 |
| d-focus+3000-3 | none | focus через 3000 мс | 178, 1, 50032 | 178, 1, 45, 50025 |
| d-focus+6000-1 | none | focus через 6000 мс | 178, 1, 50032 | 178, 1, 45, 50025 |
| d-focus+6000-2 | none | focus через 6000 мс | 178, 1, 50032 | 178, 1, 45, 50025 |
| d-focus+6000-3 | none | focus через 6000 мс | 178, 1, 50032 | 178, 1, 45, 50025 |
| a~splash-1 | before Writer, с заставкой | none | 195, 1, 50025 | 195, 1, 53, 50032 |
| a~splash-2 | before Writer, с заставкой | none | 179, 1, 50025 | 179, 1, 46, 50032 |
| a~splash-3 | before Writer, с заставкой | none | 179, 1, 50025 | 179, 1, 46, 50032 |
| n~splash-1 | none, с заставкой | none | 178, 1, 50032 | 178, 1, 45, 50025 |
| n~splash-2 | none, с заставкой | none | 178, 1, 50032 | 178, 1, 45, 50025 |
| n~splash-3 | none, с заставкой | none | 178, 1, 50032 | 178, 1, 45, 50025 |
| d-focus+500-1 | none | focus через 500 мс | 178, 1, 50032 | 178, 1, 45, 50025 |
| d-focus+500-2 | none | focus через 500 мс | 178, 1, 50032 | 178, 1, 45, 50025 |
| d-focus+500-3 | none | focus через 500 мс | 178, 1, 50032 | 178, 1, 45, 50025 |
| be8-a~splash-1 | before Writer, с заставкой | none | 193, 1, 50032 | 193, 1, 51, 50025 |
| be8-a~splash-2 | before Writer, с заставкой | none | 178, 1, 50032 | 178, 1, 45, 50025 |
| be8-a~splash-3 | before Writer, с заставкой | none | 178, 1, 50032 | 178, 1, 45, 50025 |
| be8-a-1 | before Writer | none | 178, 1, 50032 | 178, 1, 45, 50025 |
| be8-a-2 | before Writer | none | 178, 1, 50032 | 178, 1, 45, 50025 |
| be8-a-3 | before Writer | none | 178, 1, 50032 | 178, 1, 45, 50025 |
| a4-ru-a~splash-1 | before Writer, с заставкой | none | 193, 1, 50032 | 193, 1, 51, 50025 |
| a4-ru-a~splash-2 | before Writer, с заставкой | none | 178, 1, 50032 | 178, 1, 45, 50025 |
| a4-ru-a~splash-3 | before Writer, с заставкой | none | 178, 1, 50032 | 178, 1, 45, 50025 |
| a4-ru-a-1 | before Writer | none | 178, 1, 50032 | 178, 1, 45, 50025 |
| a4-ru-a-2 | before Writer | none | 178, 1, 50032 | 178, 1, 45, 50025 |
| a4-ru-a-3 | before Writer | none | 178, 1, 50032 | 178, 1, 45, 50025 |
| a4-en-a~splash-1 | before Writer, с заставкой | none | 178, 1, 50032 | 178, 1, 45, 50025 |
| a4-en-a~splash-2 | before Writer, с заставкой | none | 178, 1, 50032 | 178, 1, 45, 50025 |
| a4-en-a~splash-3 | before Writer, с заставкой | none | 178, 1, 50032 | 178, 1, 45, 50025 |
| a4-en-a-1 | before Writer | none | 178, 1, 50032 | 178, 1, 45, 50025 |
| a4-en-a-2 | before Writer | none | 178, 1, 50032 | 178, 1, 45, 50025 |
| a4-en-a-3 | before Writer | none | 178, 1, 50032 | 178, 1, 45, 50025 |

## Что программа делала в первые секунды после выхода окна Writer вперёд

### a-1: окно SALFRAME вперёд в t=700468
```
+0 ms ev=focus app=soffice.bin reason=window ms=0 ok=True
+578 ms ev=probe app=soffice.bin reason=retry ms=578 ok=False
+1235 ms ev=context app=soffice.bin why=not_text cause=entered status=not_text kind=50032 trace=33554432 nodes=1 ms=1167 wait_ms=1172
+1266 ms ev=probe app=soffice.bin reason=stale ms=688 ok=False
+1282 ms ev=probe app=soffice.bin reason=plain ms=704 ok=True
```
### a-2: окно SALFRAME вперёд в t=751765
```
+-15 ms ev=focus app=soffice.bin reason=window ms=0 ok=True
+406 ms ev=context app=soffice.bin why=not_text cause=entered status=not_text kind=50032 trace=33554432 nodes=1 ms=362 wait_ms=359
+406 ms ev=probe app=soffice.bin reason=stale ms=406 ok=False
+453 ms ev=probe app=soffice.bin reason=plain ms=453 ok=True
```
### a-3: окно SALFRAME вперёд в t=803656
```
+-31 ms ev=focus app=soffice.bin reason=window ms=0 ok=True
+375 ms ev=context app=soffice.bin why=not_text cause=entered status=not_text kind=50032 trace=33554432 nodes=1 ms=355 wait_ms=344
+375 ms ev=probe app=soffice.bin reason=stale ms=391 ok=False
+422 ms ev=probe app=soffice.bin reason=plain ms=438 ok=True
```
### b-1: окно SALFRAME вперёд в t=1207000
```
+-16 ms ev=focus app=soffice.bin reason=window ms=0 ok=True
+375 ms ev=probe app=soffice.bin reason=stale ms=391 ok=False
+437 ms ev=probe app=soffice.bin reason=plain ms=453 ok=True
```
### b-2: окно SALFRAME вперёд в t=1258546
```
+-15 ms ev=focus app=soffice.bin reason=window ms=0 ok=True
+360 ms ev=probe app=soffice.bin reason=stale ms=375 ok=False
+407 ms ev=probe app=soffice.bin reason=plain ms=422 ok=True
```
### b-3: окно SALFRAME вперёд в t=1309515
```
+-31 ms ev=focus app=soffice.bin reason=window ms=0 ok=True
+406 ms ev=probe app=soffice.bin reason=stale ms=421 ok=False
+453 ms ev=probe app=soffice.bin reason=plain ms=468 ok=True
```
### c-1: окно SALFRAME вперёд в t=1361125
```
+-16 ms ev=focus app=soffice.bin reason=window ms=0 ok=True
+406 ms ev=probe app=soffice.bin reason=stale ms=422 ok=False
+437 ms ev=probe app=soffice.bin reason=plain ms=453 ok=True
```
### c-2: окно SALFRAME вперёд в t=1412609
```
+0 ms ev=focus app=soffice.bin reason=window ms=0 ok=True
+406 ms ev=probe app=soffice.bin reason=stale ms=406 ok=False
+437 ms ev=probe app=soffice.bin reason=plain ms=437 ok=True
```
### c-3: окно SALFRAME вперёд в t=1463593
```
+-15 ms ev=focus app=soffice.bin reason=window ms=0 ok=True
+422 ms ev=probe app=soffice.bin reason=stale ms=422 ok=False
+469 ms ev=probe app=soffice.bin reason=plain ms=469 ok=True
```
### e-1: окно SALFRAME вперёд в t=1505531
```
+14515 ms ev=probe app=soffice.bin reason=plain ms=31 ok=True
+14562 ms ev=context app=soffice.bin why=not_text cause=entered status=not_text kind=50032 trace=35520528 nodes=1 ms=4 wait_ms=15
+30937 ms ev=probe app=soffice.bin reason=plain ms=0 ok=True
+30937 ms ev=focus app=soffice.bin reason=element ms=0 ok=True
+31203 ms ev=context app=soffice.bin why=unknown cause=moved status=read kind=50025 trace=24576 nodes=146 ms=210 wait_ms=203
```
### e-2: окно SALFRAME вперёд в t=1556921
```
+14563 ms ev=probe app=soffice.bin reason=plain ms=31 ok=True
+14594 ms ev=context app=soffice.bin why=not_text cause=entered status=not_text kind=50032 trace=35520528 nodes=1 ms=4 wait_ms=0
+30922 ms ev=probe app=soffice.bin reason=plain ms=0 ok=True
+30938 ms ev=focus app=soffice.bin reason=element ms=0 ok=True
+31110 ms ev=context app=soffice.bin why=unknown cause=moved status=read kind=50025 trace=24576 nodes=146 ms=135 wait_ms=125
```
### e-3: окно SALFRAME вперёд в t=1608265
```
+14500 ms ev=probe app=soffice.bin reason=plain ms=31 ok=True
+14531 ms ev=context app=soffice.bin why=not_text cause=entered status=not_text kind=50032 trace=33685520 nodes=1 ms=3 wait_ms=0
+30938 ms ev=probe app=soffice.bin reason=plain ms=16 ok=True
+30938 ms ev=focus app=soffice.bin reason=element ms=0 ok=True
+31141 ms ev=context app=soffice.bin why=unknown cause=moved status=read kind=50025 trace=24576 nodes=146 ms=145 wait_ms=141
```
### a~splash-1: окно SALFRAME вперёд в t=2756453
```
+-32 ms ev=focus app=soffice.bin reason=window ms=0 ok=True
+-32 ms ev=focus app=soffice.bin reason=window ms=0 ok=True
+375 ms ev=probe app=soffice.bin reason=stale ms=32 ok=False
+422 ms ev=focus app=soffice.bin reason=window ms=0 ok=True
+422 ms ev=focus app=soffice.bin reason=window ms=0 ok=True
+453 ms ev=probe app=soffice.bin reason=stale ms=31 ok=False
+515 ms ev=probe app=soffice.bin reason=plain ms=93 ok=True
+718 ms ev=context app=soffice.bin why=not_text cause=entered status=not_text kind=50032 trace=33554432 nodes=1 ms=5 wait_ms=234
```
### a~splash-2: окно SALFRAME вперёд в t=2807859
```
+0 ms ev=focus app=soffice.bin reason=window ms=0 ok=True
+0 ms ev=focus app=soffice.bin reason=window ms=0 ok=True
+344 ms ev=probe app=soffice.bin reason=stale ms=0 ok=False
+422 ms ev=probe app=soffice.bin reason=plain ms=78 ok=True
+594 ms ev=context app=soffice.bin why=already cause=entered status=read kind=50025 trace=24576 nodes=148 ms=253 wait_ms=532
```
### a~splash-3: окно SALFRAME вперёд в t=2859218
```
+0 ms ev=focus app=soffice.bin reason=window ms=0 ok=True
+0 ms ev=focus app=soffice.bin reason=window ms=0 ok=True
+375 ms ev=probe app=soffice.bin reason=stale ms=0 ok=False
+469 ms ev=probe app=soffice.bin reason=plain ms=94 ok=True
+625 ms ev=context app=soffice.bin why=already cause=entered status=read kind=50025 trace=24576 nodes=148 ms=262 wait_ms=562
```
### be8-a~splash-1: окно SALFRAME вперёд в t=701968
```
+-15 ms ev=probe app=soffice.bin reason=young ms=16 ok=True
+-15 ms ev=focus app=soffice.bin reason=window ms=0 ok=True
+-15 ms ev=probe app=soffice.bin reason=young ms=16 ok=True
+-15 ms ev=focus app=soffice.bin reason=window ms=0 ok=True
+844 ms ev=probe app=soffice.bin reason=young ms=47 ok=True
+844 ms ev=focus app=soffice.bin reason=window ms=0 ok=True
+844 ms ev=probe app=soffice.bin reason=young ms=47 ok=True
+844 ms ev=focus app=soffice.bin reason=window ms=0 ok=True
+1797 ms ev=probe app=soffice.bin reason=quiet_over ms=0 ok=True
+1860 ms ev=context app=soffice.bin why=not_text cause=entered status=not_text kind=50032 trace=33554432 nodes=1 ms=71 wait_ms=63
+1860 ms ev=probe app=soffice.bin reason=stale ms=47 ok=False
+1860 ms ev=probe app=soffice.bin reason=plain ms=47 ok=True
```
### be8-a~splash-2: окно SALFRAME вперёд в t=756203
```
+-32 ms ev=probe app=soffice.bin reason=young ms=15 ok=True
+-32 ms ev=focus app=soffice.bin reason=window ms=0 ok=True
+-32 ms ev=probe app=soffice.bin reason=young ms=15 ok=True
+-32 ms ev=focus app=soffice.bin reason=window ms=0 ok=True
+953 ms ev=probe app=soffice.bin reason=quiet_over ms=0 ok=True
+968 ms ev=context app=soffice.bin why=not_text cause=entered status=not_text kind=50032 trace=33554432 nodes=1 ms=16 wait_ms=15
+968 ms ev=probe app=soffice.bin reason=plain ms=15 ok=True
```
### be8-a~splash-3: окно SALFRAME вперёд в t=807390
```
+0 ms ev=probe app=soffice.bin reason=young ms=0 ok=True
+0 ms ev=focus app=soffice.bin reason=window ms=0 ok=True
+1000 ms ev=probe app=soffice.bin reason=quiet_over ms=0 ok=True
+1000 ms ev=context app=soffice.bin why=not_text cause=entered status=not_text kind=50032 trace=33554432 nodes=1 ms=14 wait_ms=0
+1000 ms ev=probe app=soffice.bin reason=plain ms=0 ok=True
```
### be8-a-1: окно SALFRAME вперёд в t=858843
```
+-15 ms ev=probe app=soffice.bin reason=young ms=16 ok=True
+-15 ms ev=focus app=soffice.bin reason=window ms=0 ok=True
+985 ms ev=probe app=soffice.bin reason=quiet_over ms=0 ok=True
+985 ms ev=context app=soffice.bin why=not_text cause=entered status=not_text kind=50032 trace=33554432 nodes=1 ms=14 wait_ms=0
+985 ms ev=probe app=soffice.bin reason=plain ms=0 ok=True
```
### be8-a-2: окно SALFRAME вперёд в t=910140
```
+-31 ms ev=probe app=soffice.bin reason=young ms=0 ok=True
+-31 ms ev=focus app=soffice.bin reason=window ms=0 ok=True
+969 ms ev=probe app=soffice.bin reason=quiet_over ms=0 ok=True
+985 ms ev=context app=soffice.bin why=not_text cause=entered status=not_text kind=50032 trace=33554432 nodes=1 ms=13 wait_ms=16
+985 ms ev=probe app=soffice.bin reason=plain ms=16 ok=True
```
### be8-a-3: окно SALFRAME вперёд в t=961234
```
+-16 ms ev=probe app=soffice.bin reason=young ms=15 ok=True
+-16 ms ev=focus app=soffice.bin reason=window ms=0 ok=True
+969 ms ev=probe app=soffice.bin reason=quiet_over ms=0 ok=True
+969 ms ev=context app=soffice.bin why=not_text cause=entered status=not_text kind=50032 trace=33554432 nodes=1 ms=15 wait_ms=0
+969 ms ev=probe app=soffice.bin reason=plain ms=0 ok=True
```
### a4-ru-a~splash-1: окно SALFRAME вперёд в t=724828
```
+-32 ms ev=focus app=soffice.bin reason=window ms=0 ok=True
+-32 ms ev=focus app=soffice.bin reason=window ms=0 ok=True
+15 ms ev=probe app=soffice.bin reason=stale ms=15 ok=False
+31 ms ev=probe app=soffice.bin reason=plain ms=31 ok=True
+31 ms ev=context app=soffice.bin why=not_text cause=entered status=not_text kind=50032 trace=33554432 nodes=1 ms=4 wait_ms=0
```
### a4-ru-a~splash-2: окно SALFRAME вперёд в t=771015
```
+-15 ms ev=probe app=soffice.bin reason=young ms=0 ok=True
+-15 ms ev=focus app=soffice.bin reason=window ms=0 ok=True
+-15 ms ev=probe app=soffice.bin reason=young ms=0 ok=True
+-15 ms ev=focus app=soffice.bin reason=window ms=0 ok=True
+985 ms ev=probe app=soffice.bin reason=quiet_over ms=0 ok=True
+1000 ms ev=context app=soffice.bin why=not_text cause=entered status=not_text kind=50032 trace=33554432 nodes=1 ms=16 wait_ms=15
+1000 ms ev=probe app=soffice.bin reason=plain ms=15 ok=True
```
### a4-ru-a~splash-3: окно SALFRAME вперёд в t=829250
```
+0 ms ev=probe app=soffice.bin reason=young ms=16 ok=True
+0 ms ev=focus app=soffice.bin reason=window ms=0 ok=True
+0 ms ev=probe app=soffice.bin reason=young ms=16 ok=True
+0 ms ev=focus app=soffice.bin reason=window ms=0 ok=True
+984 ms ev=probe app=soffice.bin reason=quiet_over ms=0 ok=True
+984 ms ev=context app=soffice.bin why=not_text cause=entered status=not_text kind=50032 trace=33554432 nodes=1 ms=13 wait_ms=0
+984 ms ev=probe app=soffice.bin reason=plain ms=0 ok=True
```
### a4-ru-a-1: окно SALFRAME вперёд в t=886828
```
+-16 ms ev=probe app=soffice.bin reason=young ms=16 ok=True
+-16 ms ev=focus app=soffice.bin reason=window ms=0 ok=True
+968 ms ev=probe app=soffice.bin reason=quiet_over ms=0 ok=True
+984 ms ev=context app=soffice.bin why=not_text cause=entered status=not_text kind=50032 trace=33554432 nodes=1 ms=15 wait_ms=16
+984 ms ev=probe app=soffice.bin reason=plain ms=16 ok=True
```
### a4-ru-a-2: окно SALFRAME вперёд в t=945171
```
+-15 ms ev=probe app=soffice.bin reason=young ms=0 ok=True
+-15 ms ev=focus app=soffice.bin reason=window ms=0 ok=True
+1000 ms ev=probe app=soffice.bin reason=quiet_over ms=0 ok=True
+1000 ms ev=context app=soffice.bin why=not_text cause=entered status=not_text kind=50032 trace=33554432 nodes=1 ms=14 wait_ms=0
+1000 ms ev=probe app=soffice.bin reason=plain ms=0 ok=True
```
### a4-ru-a-3: окно SALFRAME вперёд в t=1003234
```
+-16 ms ev=probe app=soffice.bin reason=young ms=0 ok=True
+0 ms ev=focus app=soffice.bin reason=window ms=0 ok=True
+984 ms ev=probe app=soffice.bin reason=quiet_over ms=0 ok=True
+1000 ms ev=context app=soffice.bin why=not_text cause=entered status=not_text kind=50032 trace=33554432 nodes=1 ms=14 wait_ms=16
+1000 ms ev=probe app=soffice.bin reason=plain ms=16 ok=True
```
### a4-en-a~splash-1: окно SALFRAME вперёд в t=1086781
```
+-31 ms ev=probe app=soffice.bin reason=young ms=0 ok=True
+-31 ms ev=focus app=soffice.bin reason=window ms=0 ok=True
+-31 ms ev=probe app=soffice.bin reason=young ms=0 ok=True
+-31 ms ev=focus app=soffice.bin reason=window ms=0 ok=True
+969 ms ev=probe app=soffice.bin reason=quiet_over ms=0 ok=True
+984 ms ev=context app=soffice.bin why=not_text cause=entered status=not_text kind=50032 trace=33554432 nodes=1 ms=16 wait_ms=15
+984 ms ev=probe app=soffice.bin reason=plain ms=15 ok=True
```
### a4-en-a~splash-2: окно SALFRAME вперёд в t=1144796
```
+-15 ms ev=probe app=soffice.bin reason=young ms=16 ok=True
+-15 ms ev=focus app=soffice.bin reason=window ms=0 ok=True
+-15 ms ev=probe app=soffice.bin reason=young ms=16 ok=True
+-15 ms ev=focus app=soffice.bin reason=window ms=0 ok=True
+969 ms ev=probe app=soffice.bin reason=quiet_over ms=0 ok=True
+969 ms ev=context app=soffice.bin why=not_text cause=entered status=not_text kind=50032 trace=33554432 nodes=1 ms=14 wait_ms=0
+969 ms ev=probe app=soffice.bin reason=plain ms=0 ok=True
```
### a4-en-a~splash-3: окно SALFRAME вперёд в t=1202609
```
+-16 ms ev=probe app=soffice.bin reason=young ms=15 ok=True
+-16 ms ev=focus app=soffice.bin reason=window ms=0 ok=True
+-16 ms ev=probe app=soffice.bin reason=young ms=15 ok=True
+-16 ms ev=focus app=soffice.bin reason=window ms=0 ok=True
+969 ms ev=probe app=soffice.bin reason=quiet_over ms=0 ok=True
+969 ms ev=context app=soffice.bin why=not_text cause=entered status=not_text kind=50032 trace=33554432 nodes=1 ms=13 wait_ms=0
+969 ms ev=probe app=soffice.bin reason=plain ms=0 ok=True
```
### a4-en-a-1: окно SALFRAME вперёд в t=1260203
```
+-32 ms ev=probe app=soffice.bin reason=young ms=15 ok=True
+-32 ms ev=focus app=soffice.bin reason=window ms=0 ok=True
+953 ms ev=probe app=soffice.bin reason=quiet_over ms=0 ok=True
+968 ms ev=context app=soffice.bin why=not_text cause=entered status=not_text kind=50032 trace=33554432 nodes=1 ms=14 wait_ms=15
+968 ms ev=probe app=soffice.bin reason=plain ms=15 ok=True
```
### a4-en-a-2: окно SALFRAME вперёд в t=1317656
```
+-31 ms ev=probe app=soffice.bin reason=young ms=0 ok=True
+-16 ms ev=focus app=soffice.bin reason=window ms=0 ok=True
+984 ms ev=probe app=soffice.bin reason=quiet_over ms=0 ok=True
+1000 ms ev=context app=soffice.bin why=not_text cause=entered status=not_text kind=50032 trace=33554432 nodes=1 ms=15 wait_ms=16
+1000 ms ev=probe app=soffice.bin reason=plain ms=16 ok=True
```
### a4-en-a-3: окно SALFRAME вперёд в t=1375109
```
+-16 ms ev=probe app=soffice.bin reason=young ms=0 ok=True
+-16 ms ev=focus app=soffice.bin reason=window ms=0 ok=True
+984 ms ev=probe app=soffice.bin reason=quiet_over ms=0 ok=True
+1000 ms ev=context app=soffice.bin why=not_text cause=entered status=not_text kind=50032 trace=33554432 nodes=1 ms=14 wait_ms=16
+1000 ms ev=probe app=soffice.bin reason=plain ms=16 ok=True
```
