//! 给 `vaultine-bridge.exe` 打上 Windows 版本资源。
//!
//! 之前只有主程序带版本资源，bridge 的 `FileVersion` 是空的——安装目录里两个 exe，
//! 右键属性一个有一个没有，排查问题时也分不清桥程序是哪一版装出来的。
//! 版本号从 `CARGO_PKG_VERSION` 读，跟 workspace 一起走，不再有第二个写入点。

fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rerun-if-env-changed=CARGO_PKG_VERSION");

    // 非 Windows 目标不需要资源脚本（bridge 只发 Windows，但别在别的平台上炸掉）
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows") {
        return;
    }

    let ver = std::env::var("CARGO_PKG_VERSION").unwrap_or_else(|_| "0.0.0".into());
    let mut nums = [0u32; 4];
    for (i, part) in ver.split('.').take(4).enumerate() {
        // 预发布标识（-beta 之类）忽略掉，只取纯数字
        let digits: String = part.chars().take_while(|c| c.is_ascii_digit()).collect();
        nums[i] = digits.parse().unwrap_or(0);
    }
    let quad = format!("{}, {}, {}, {}", nums[0], nums[1], nums[2], nums[3]);
    let dotted = format!("{}.{}.{}.{}", nums[0], nums[1], nums[2], nums[3]);

    let rc = format!(
        r#"1 VERSIONINFO
FILEVERSION {quad}
PRODUCTVERSION {quad}
FILEFLAGSMASK 0x3fL
FILEFLAGS 0x0L
FILEOS 0x40004L
FILETYPE 0x1L
FILESUBTYPE 0x0L
BEGIN
  BLOCK "StringFileInfo"
  BEGIN
    BLOCK "040904b0"
    BEGIN
      VALUE "CompanyName", "AZE"
      VALUE "FileDescription", "Vaultine 浏览器桥"
      VALUE "FileVersion", "{dotted}"
      VALUE "InternalName", "vaultine-bridge"
      VALUE "LegalCopyright", "© 2026 AZE"
      VALUE "OriginalFilename", "vaultine-bridge.exe"
      VALUE "ProductName", "Vaultine"
      VALUE "ProductVersion", "{dotted}"
    END
  END
  BLOCK "VarFileInfo"
  BEGIN
    VALUE "Translation", 0x409, 1200
  END
END
"#
    );

    let out = std::env::var("OUT_DIR").expect("OUT_DIR 缺失");
    let rc_path = std::path::Path::new(&out).join("vaultine-bridge.rc");
    std::fs::write(&rc_path, rc).expect("写 rc 文件失败");
    // 资源编不进去就别静默继续——版本资源缺失正是这次要修的问题
    if let Err(e) = embed_resource::compile(&rc_path, embed_resource::NONE).manifest_optional() {
        panic!("编译版本资源失败：{e:?}");
    }
}