# Разведка 13 декабря (сборка 14aab07), не стенд: написано под снимок m4-apps.
# Program matrix, step A: profiles and test documents inside the guest (C:\ls\mx). Texts: the stand's own invented phrases.
. "$PSScriptRoot\mx-lib.ps1"
$u8 = New-Object Text.UTF8Encoding($false); $u8bom = New-Object Text.UTF8Encoding($true)
$stage = Join-Path $MxDir 'mx-guest'; Remove-Item $stage -Recurse -Force -EA SilentlyContinue
foreach ($d in 'ff-mx', 'tb-mx', 'notes-ru', 'notes-en', 'qon') { New-Item -ItemType Directory -Force (Join-Path $stage $d) | Out-Null }
function Put([string]$rel, [string]$text, $enc = $u8) { [IO.File]::WriteAllText((Join-Path $stage $rel), $text, $enc) }

Put 'ff-mx\user.js' @'
user_pref("browser.aboutwelcome.enabled", false);
user_pref("browser.preonboarding.enabled", false);
user_pref("startup.homepage_welcome_url", "");
user_pref("startup.homepage_welcome_url.additional", "");
user_pref("startup.homepage_override_url", "");
user_pref("browser.startup.homepage_override.mstone", "ignore");
user_pref("browser.startup.upgradeDialog.enabled", false);
user_pref("browser.shell.checkDefaultBrowser", false);
user_pref("browser.sessionstore.resume_from_crash", false);
user_pref("browser.tabs.warnOnClose", false);
user_pref("browser.warnOnQuit", false);
user_pref("datareporting.policy.dataSubmissionEnabled", false);
user_pref("datareporting.policy.dataSubmissionPolicyBypassNotification", true);
user_pref("toolkit.telemetry.reportingpolicy.firstRun", false);
user_pref("app.update.auto", false);
user_pref("browser.messaging-system.whatsNewPanel.enabled", false);
user_pref("browser.newtabpage.enabled", false);
user_pref("browser.translations.automaticallyPopup", false);
'@
Put 'ff-mx\xulstore.json' '{"chrome://browser/content/browser.xhtml":{"main-window":{"screenX":"0","screenY":"0","width":"1024","height":"728","sizemode":"maximized"}}}'

Put 'tb-mx\user.js' @'
user_pref("mail.shell.checkDefaultClient", false);
user_pref("mail.shell.checkDefaultMail", false);
user_pref("mailnews.start_page.enabled", false);
user_pref("mail.provider.suppress_dialog_on_startup", true);
user_pref("mail.winsearch.firstRunDone", true);
user_pref("mail.rights.version", 1);
user_pref("mail.inappnotifications.enabled", false);
user_pref("mail.spotlight.firstRunDone", true);
user_pref("datareporting.policy.dataSubmissionEnabled", false);
user_pref("datareporting.policy.dataSubmissionPolicyBypassNotification", true);
user_pref("app.update.auto", false);
user_pref("app.donation_appeal.enabled", false);
user_pref("mail.accountmanager.accounts", "account1,account2");
user_pref("mail.accountmanager.defaultaccount", "account2");
user_pref("mail.accountmanager.localfoldersserver", "server1");
user_pref("mail.account.account1.server", "server1");
user_pref("mail.server.server1.type", "none");
user_pref("mail.server.server1.name", "Local Folders");
user_pref("mail.server.server1.hostname", "Local Folders");
user_pref("mail.server.server1.userName", "nobody");
user_pref("mail.account.account2.server", "server2");
user_pref("mail.account.account2.identities", "id1");
user_pref("mail.server.server2.type", "pop3");
user_pref("mail.server.server2.name", "stand@example.invalid");
user_pref("mail.server.server2.hostname", "mail.example.invalid");
user_pref("mail.server.server2.userName", "stand");
user_pref("mail.server.server2.login_at_startup", false);
user_pref("mail.server.server2.check_new_mail", false);
user_pref("mail.server.server2.download_on_biff", false);
user_pref("mail.identity.id1.fullName", "Stand Tester");
user_pref("mail.identity.id1.useremail", "stand@example.invalid");
user_pref("mail.identity.id1.valid", true);
user_pref("mail.identity.id1.compose_html", true);
user_pref("mail.compose.autosave", false);
user_pref("mail.SpellCheckBeforeSend", false);
'@

foreach ($l in 'ru', 'en') {
  $t = $DocText[$l]
  Put "doc-$l.txt" ($t -replace "`n", "`r`n") $u8bom
  Put "notes-$l\stand-$l.md" ("stand-$l`n========`n`n" + $t + "`n")
  $eml = "X-Unsent: 1`r`nFrom: Stand Tester <stand@example.invalid>`r`nTo: stand@example.invalid`r`nSubject: stand-$l`r`nMIME-Version: 1.0`r`nContent-Type: text/plain; charset=UTF-8`r`nContent-Transfer-Encoding: 8bit`r`n`r`n" + ($t -replace "`n", "`r`n") + "`r`n"
  Put "tb-$l.eml" $eml
}
Put 'qon\QOwnNotes-ru.ini' "[General]`r`nnotesPath=C:/ls/mx/notes-ru`r`n"
Put 'qon\QOwnNotes-en.ini' "[General]`r`nnotesPath=C:/ls/mx/notes-en`r`n"

G { Remove-Item C:\ls\mx -Recurse -Force -EA SilentlyContinue; New-Item -ItemType Directory -Force C:\ls\mx | Out-Null }
Copy-Item -ToSession (Sess) -Path "$stage\*" -Destination 'C:\ls\mx\' -Recurse -Force
G { New-Item -ItemType Directory -Force C:\ls\app | Out-Null }
Copy-Item -ToSession (Sess) -Path 'C:\Projects\Language Switcher\verified-builds\typoglot-14aab07.exe' -Destination 'C:\ls\app\typoglot.exe' -Force
Copy-Item -ToSession (Sess) -Path (Join-Path $Repo 'spikes\pages\chat.html') -Destination 'C:\ls\pages\chat.html' -Force
G { "guest C:\ls\mx: $((Get-ChildItem C:\ls\mx -Recurse -File | % { $_.FullName.Substring(9) + ' ' + $_.Length }) -join '; ')"; "typoglot in guest: $((Get-FileHash C:\ls\app\typoglot.exe).Hash)" }
# Writer documents: converted from the text files by LibreOffice itself, without a window
G { $p = Start-Process 'C:\Program Files\LibreOffice\program\soffice.exe' -ArgumentList '--headless', '--norestore', '--infilter="Text (encoded):UTF8,CRLF,,,"', '--convert-to', 'odt', '--outdir', 'C:\ls\mx', 'C:\ls\mx\doc-ru.txt', 'C:\ls\mx\doc-en.txt' -Wait -PassThru; "soffice convert exit $($p.ExitCode): $((Get-ChildItem C:\ls\mx\*.odt | % { "$($_.Name) $($_.Length)" }) -join ', ')" }
