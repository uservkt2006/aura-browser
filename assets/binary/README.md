# File nhị phân (base64)

Thư mục này chứa bản mã hóa base64 của các file nhị phân cần để build
(icon, logo, font Be Vietnam Pro) vì kênh đẩy mã nguồn chỉ truyền được văn bản.
Giải mã trước khi build:

```bash
cd assets/binary
for f in *.b64; do base64 -d "$f" > "/tmp/${f%.b64}"; done
cp /tmp/aura.ico /tmp/icon.png /tmp/logo.png ..
cp /tmp/BeVietnamPro-*.ttf ../fonts/
```

PowerShell:

```powershell
Get-ChildItem assets\binary\*.b64 | ForEach-Object {
  $out = $_.Name -replace '\.b64$',''
  [IO.File]::WriteAllBytes("$env:TEMP\$out", [Convert]::FromBase64String((Get-Content $_.FullName -Raw)))
}
Copy-Item $env:TEMP\aura.ico, $env:TEMP\icon.png, $env:TEMP\logo.png assets\
Copy-Item $env:TEMP\BeVietnamPro-*.ttf assets\fonts\
```
