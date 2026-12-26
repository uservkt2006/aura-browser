fn main() {
    // Client ID Google (tùy chọn) nhúng khi có google.json trong thư mục này.
    println!("cargo:rerun-if-changed=google.json");
    let out = std::path::Path::new(&std::env::var("OUT_DIR").unwrap()).join("google.json");
    std::fs::write(out, std::fs::read("google.json").unwrap_or_default()).unwrap();
    println!("cargo:rerun-if-changed=assets/aura.ico");
    let mut res = winresource::WindowsResource::new();
    res.set_icon("assets/aura.ico");
    // Metadata PE đầy đủ: phần mềm diệt virus ít gắn cờ nhầm tệp có
    // danh tính rõ ràng (tên công ty, bản quyền, phiên bản) hơn tệp trống.
    res.set("ProductName", "Aura");
    res.set("FileDescription", "Aura Browser");
    res.set("CompanyName", "Võ Khắc Tâm");
    res.set("LegalCopyright", "Copyright (C) 2026 Võ Khắc Tâm. Dựa trên mã nguồn mở Madify của madriztra, giấy phép MIT.");
    res.set("OriginalFilename", "Aura.exe");
    // Manifest ứng dụng: asInvoker (không xin quyền admin) + danh sách OS hỗ trợ.
    // Không đặt dpiAware ở đây; DPI vẫn chỉnh bằng mã (main.rs) để
    // hành vi thu phóng không đổi.
    res.set_manifest(MANIFEST);
    res.compile().expect("không nhúng được resource vào exe");
}

const MANIFEST: &str = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<assembly xmlns="urn:schemas-microsoft-com:asm.v1" manifestVersion="1.0">
  <assemblyIdentity type="win32" name="Aura.Browser" version="1.4.0.0" processorArchitecture="*"/>
  <trustInfo xmlns="urn:schemas-microsoft-com:asm.v3"><security><requestedPrivileges>
    <requestedExecutionLevel level="asInvoker" uiAccess="false"/>
  </requestedPrivileges></security></trustInfo>
  <compatibility xmlns="urn:schemas-microsoft-com:compatibility.v1"><application>
    <supportedOS Id="{35138b9a-5d96-4fbd-8e2d-a2440225f93a}"/>
    <supportedOS Id="{4a2f28e3-53b9-4441-ba9c-d69d4a4a6e38}"/>
    <supportedOS Id="{1f676c76-80e1-4239-95bb-83d0f6d0da78}"/>
    <supportedOS Id="{8e0f7a12-bfb3-4fe8-b9a5-48fd50a15a9a}"/>
  </application></compatibility>
</assembly>"#;
