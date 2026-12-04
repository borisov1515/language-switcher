# Тестовый сервер-заглушка на 127.0.0.1:8099 (внутри ВМ, без сети): отдаёт пустую страницу, чтобы Chrome/Edge записали адрес в историю как успешный визит.
$l = New-Object System.Net.Sockets.TcpListener([Net.IPAddress]::Loopback, 8099); $l.Start()
$body = [Text.Encoding]::UTF8.GetBytes('<!DOCTYPE html><html><head><meta charset="utf-8"><title>seed</title></head><body>seed</body></html>')
while ($true) {
  $c = $l.AcceptTcpClient(); try { $s = $c.GetStream(); $buf = New-Object byte[] 4096; $null = $s.Read($buf, 0, 4096)
    $h = [Text.Encoding]::ASCII.GetBytes("HTTP/1.1 200 OK`r`nContent-Type: text/html; charset=utf-8`r`nContent-Length: $($body.Length)`r`nConnection: close`r`n`r`n")
    $s.Write($h, 0, $h.Length); $s.Write($body, 0, $body.Length); $s.Flush() } catch {} finally { $c.Close() } }
