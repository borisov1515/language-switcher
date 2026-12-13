; Typoglot: дополнения к штатному установщику Tauri (NSIS). Решение и причины — ADR-042
; в portal/decisions.html. Файл в UTF-8 с BOM: иначе makensis читает кириллицу как ANSI.
;
; Что здесь добавлено к шаблону Tauri:
;   - страница «Параметры» после копирования файлов: автозапуск и ярлык на рабочем столе;
;   - автозапуск включает и выключает сама программа (`typoglot.exe --autostart on|off|query`),
;     установщик в реестр не пишет: формат записи и файл настроек живут в одном месте;
;   - при удалении убираются следы, о которых шаблон не знает.
;
; Шаблон подключает этот файл раньше, чем объявляет свои переменные ($PassiveMode, $UpdateMode),
; поэтому функции собраны в макрос TG_FUNCTIONS и вставляются позже, из NSIS_HOOK_PREFINISHPAGE.

; Автозапуск при первой установке: 1 — отмечен, 0 — снят. Владелец выбрал «отмечен»
; на карточке 10 декабря 2026 (ADR-042).
!define TG_AUTOSTART_DEFAULT 1

; Коды выхода `typoglot.exe --autostart query` (crates/settings/src/autostart.rs, exit_code).
!define TG_EXIT_WANTED 10
!define TG_EXIT_NOT_WANTED 11

; Папка данных программы в %LOCALAPPDATA% и её имя до переименования (app/src/platform.rs).
!define TG_DATA_DIR "Typoglot"
!define TG_LEGACY_DATA_DIR "LanguageSwitcher"

!define TG_STARTUP_APPROVED "Software\Microsoft\Windows\CurrentVersion\Explorer\StartupApproved\Run"

Var TgAutostartState   ; 1 — включить, 0 — выключить
Var TgAutostartKnown   ; 1 — человек уже выбирал раньше (в программе или при прошлой установке)
Var TgHadDesktopLink   ; 1 — ярлык на рабочем столе был до установки
Var TgExitCode

Var TgPageTitle
Var TgPageSubtitle
Var TgAutostartText
Var TgAutostartHint

Var TgDialog
Var TgAutostartBox
Var TgDesktopBox
Var TgBoxState
Var TgBackButton

!macro TG_FUNCTIONS
  ; Тексты страницы. Язык мастера уже выбран по языку Windows; для языка без перевода — английский.
  Function TgLoadTexts
    StrCpy $TgPageTitle "Options"
    StrCpy $TgPageSubtitle "Choose how Typoglot starts."
    StrCpy $TgAutostartText "Start Typoglot when I sign in to Windows"
    StrCpy $TgAutostartHint "Typoglot runs in the background and shows an icon near the clock. You can change this later in Settings."
    ${Switch} $LANGUAGE
    ${Case} 1049 ; Russian
      StrCpy $TgPageTitle "Параметры"
      StrCpy $TgPageSubtitle "Выберите, как запускать Typoglot."
      StrCpy $TgAutostartText "Запускать Typoglot при входе в Windows"
      StrCpy $TgAutostartHint "Typoglot работает в фоне, значок находится рядом с часами. Изменить это можно позже в настройках."
      ${Break}
    ${Case} 1058 ; Ukrainian
      StrCpy $TgPageTitle "Параметри"
      StrCpy $TgPageSubtitle "Виберіть, як запускати Typoglot."
      StrCpy $TgAutostartText "Запускати Typoglot під час входу у Windows"
      StrCpy $TgAutostartHint "Typoglot працює у фоні, значок розташований біля годинника. Змінити це можна пізніше в налаштуваннях."
      ${Break}
    ${Case} 1034 ; Spanish
      StrCpy $TgPageTitle "Opciones"
      StrCpy $TgPageSubtitle "Elija cómo se inicia Typoglot."
      StrCpy $TgAutostartText "Iniciar Typoglot al iniciar sesión en Windows"
      StrCpy $TgAutostartHint "Typoglot funciona en segundo plano y muestra un icono junto al reloj. Puede cambiarlo más tarde en los ajustes."
      ${Break}
    ${Case} 1036 ; French
      StrCpy $TgPageTitle "Options"
      StrCpy $TgPageSubtitle "Choisissez comment Typoglot démarre."
      StrCpy $TgAutostartText "Lancer Typoglot à l'ouverture de session Windows"
      StrCpy $TgAutostartHint "Typoglot fonctionne en arrière-plan et affiche une icône près de l'horloge. Vous pourrez modifier ce choix plus tard dans les paramètres."
      ${Break}
    ${Case} 1040 ; Italian
      StrCpy $TgPageTitle "Opzioni"
      StrCpy $TgPageSubtitle "Scegli come avviare Typoglot."
      StrCpy $TgAutostartText "Avvia Typoglot all'accesso a Windows"
      StrCpy $TgAutostartHint "Typoglot funziona in background e mostra un'icona vicino all'orologio. Puoi cambiare questa scelta in seguito nelle impostazioni."
      ${Break}
    ${Case} 2070 ; Portuguese
      StrCpy $TgPageTitle "Opções"
      StrCpy $TgPageSubtitle "Escolha como o Typoglot é iniciado."
      StrCpy $TgAutostartText "Iniciar o Typoglot ao iniciar sessão no Windows"
      StrCpy $TgAutostartHint "O Typoglot funciona em segundo plano e mostra um ícone junto ao relógio. Pode alterar isto mais tarde nas definições."
      ${Break}
    ${Case} 1046 ; PortugueseBR
      StrCpy $TgPageTitle "Opções"
      StrCpy $TgPageSubtitle "Escolha como o Typoglot é iniciado."
      StrCpy $TgAutostartText "Iniciar o Typoglot ao entrar no Windows"
      StrCpy $TgAutostartHint "O Typoglot funciona em segundo plano e mostra um ícone ao lado do relógio. Você pode alterar isso depois nas configurações."
      ${Break}
    ${Case} 1055 ; Turkish
      StrCpy $TgPageTitle "Seçenekler"
      StrCpy $TgPageSubtitle "Typoglot'un nasıl başlayacağını seçin."
      StrCpy $TgAutostartText "Windows'ta oturum açıldığında Typoglot'u başlat"
      StrCpy $TgAutostartHint "Typoglot arka planda çalışır ve saatin yanında bir simge gösterir. Bunu daha sonra ayarlardan değiştirebilirsiniz."
      ${Break}
    ${EndSwitch}
  FunctionEnd

  ; Что человек выбрал раньше. Если программа не ответила (например, запуск запрещён политикой),
  ; остаётся значение по умолчанию.
  Function TgQueryAutostart
    StrCpy $TgAutostartKnown 0
    StrCpy $TgAutostartState ${TG_AUTOSTART_DEFAULT}
    ClearErrors
    ExecWait '"$INSTDIR\${MAINBINARYNAME}.exe" --autostart query' $TgExitCode
    ${IfNot} ${Errors}
      ${If} $TgExitCode = ${TG_EXIT_WANTED}
        StrCpy $TgAutostartKnown 1
        StrCpy $TgAutostartState 1
      ${ElseIf} $TgExitCode = ${TG_EXIT_NOT_WANTED}
        StrCpy $TgAutostartKnown 1
        StrCpy $TgAutostartState 0
      ${EndIf}
    ${EndIf}
  FunctionEnd

  Function TgApplyAutostart
    ClearErrors
    ${If} $TgAutostartState = 1
      ExecWait '"$INSTDIR\${MAINBINARYNAME}.exe" --autostart on' $TgExitCode
    ${Else}
      ExecWait '"$INSTDIR\${MAINBINARYNAME}.exe" --autostart off' $TgExitCode
    ${EndIf}
  FunctionEnd

  Function TgOptionsPage
    ; В режиме /P страниц нет, выбор по умолчанию уже применён в NSIS_HOOK_POSTINSTALL.
    ${IfThen} $PassiveMode = 1 ${|} Abort ${|}

    !insertmacro MUI_HEADER_TEXT "$TgPageTitle" "$TgPageSubtitle"
    nsDialogs::Create 1018
    Pop $TgDialog
    ${IfThen} $(^RTL) = 1 ${|} nsDialogs::SetRTL $(^RTL) ${|}

    ${NSD_CreateCheckbox} 0 8u 100% 12u "$TgAutostartText"
    Pop $TgAutostartBox
    ${IfThen} $TgAutostartState = 1 ${|} ${NSD_Check} $TgAutostartBox ${|}

    ${NSD_CreateLabel} 12u 23u -12u 24u "$TgAutostartHint"
    Pop $TgBoxState

    ${NSD_CreateCheckbox} 0 58u 100% 12u "$(createDesktop)"
    Pop $TgDesktopBox
    ${IfThen} $TgHadDesktopLink = 1 ${|} ${NSD_Check} $TgDesktopBox ${|}

    ; Файлы уже скопированы: возвращаться некуда.
    GetDlgItem $TgBackButton $HWNDPARENT 3
    EnableWindow $TgBackButton 0

    ${NSD_SetFocus} $TgAutostartBox
    nsDialogs::Show
  FunctionEnd

  Function TgOptionsLeave
    ${NSD_GetState} $TgAutostartBox $TgBoxState
    ${If} $TgBoxState = ${BST_CHECKED}
      StrCpy $TgAutostartState 1
    ${Else}
      StrCpy $TgAutostartState 0
    ${EndIf}
    Call TgApplyAutostart

    ${NSD_GetState} $TgDesktopBox $TgBoxState
    ${IfThen} $TgBoxState = ${BST_CHECKED} ${|} Call CreateOrUpdateDesktopShortcut ${|}
  FunctionEnd
!macroend

!macro NSIS_HOOK_PREINSTALL
  StrCpy $TgHadDesktopLink 0
  ${IfThen} ${FileExists} "$DESKTOP\${PRODUCTNAME}.lnk" ${|} StrCpy $TgHadDesktopLink 1 ${|}
!macroend

!macro NSIS_HOOK_POSTINSTALL
  Call TgLoadTexts
  Call TgQueryAutostart
  ${If} ${Silent}
  ${OrIf} $PassiveMode = 1
    ; Установка без страниц. Обновление (/UPDATE) ничего не меняет; первая установка получает
    ; выбор по умолчанию. Ярлык на рабочем столе шаблон в этих режимах создаёт сам: убираем,
    ; если его не было, чтобы тихая установка совпадала с обычной.
    ${If} $UpdateMode <> 1
      ${IfThen} $TgAutostartKnown <> 1 ${|} Call TgApplyAutostart ${|}
      ${IfThen} $TgHadDesktopLink <> 1 ${|} Delete "$DESKTOP\${PRODUCTNAME}.lnk" ${|}
    ${EndIf}
  ${Else}
    ; После копирования сразу открыть страницу «Параметры», без лишнего «Далее».
    SetAutoClose true
  ${EndIf}
!macroend

!macro NSIS_HOOK_PREFINISHPAGE
  ; Страница «Параметры» между копированием файлов и последней страницей.
  Page custom TgOptionsPage TgOptionsLeave
  !insertmacro TG_FUNCTIONS
  ; На последней странице остаётся одна галочка «Запустить Typoglot»: ярлык на рабочем столе
  ; переехал на страницу «Параметры».
  !undef MUI_FINISHPAGE_SHOWREADME
  !undef MUI_FINISHPAGE_SHOWREADME_TEXT
  !undef MUI_FINISHPAGE_SHOWREADME_FUNCTION
!macroend

!macro NSIS_HOOK_POSTUNINSTALL
  ; Шаблон уже убрал файлы, ярлыки, запись «Программы и компоненты» и запись автозапуска.
  ; При обновлении (/UPDATE) остальное должно пережить замену файлов.
  ${If} $UpdateMode <> 1
    ; Отметка «выключено в диспетчере задач» для записи автозапуска.
    DeleteRegValue HKCU "${TG_STARTUP_APPROVED}" "${PRODUCTNAME}"
    ${If} $DeleteAppDataCheckboxState = 1
      ; «Удалить данные приложения»: настройки и журнал работы. Папку WebView2 шаблон удаляет сам.
      SetShellVarContext current
      Delete "$LOCALAPPDATA\${TG_DATA_DIR}\settings.json"
      Delete "$LOCALAPPDATA\${TG_DATA_DIR}\settings.json.tmp"
      Delete "$LOCALAPPDATA\${TG_DATA_DIR}\settings.json.bad"
      ; Журнал работы и запись о сбое (ADR-016): в них только коды и числа, но это тоже данные.
      Delete "$LOCALAPPDATA\${TG_DATA_DIR}\journal\typoglot.jsonl"
      Delete "$LOCALAPPDATA\${TG_DATA_DIR}\journal\typoglot.jsonl.1"
      Delete "$LOCALAPPDATA\${TG_DATA_DIR}\journal\crash.jsonl"
      RMDir "$LOCALAPPDATA\${TG_DATA_DIR}\journal"
      RMDir "$LOCALAPPDATA\${TG_DATA_DIR}"
      Delete "$LOCALAPPDATA\${TG_LEGACY_DATA_DIR}\settings.json"
      RMDir "$LOCALAPPDATA\${TG_LEGACY_DATA_DIR}"
    ${EndIf}
  ${EndIf}
!macroend
