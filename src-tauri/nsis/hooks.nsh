; 安装器钩子：Tauri 的 NSIS 模板会 include 这个文件，并调用下面这几个宏。
; 只做「安装器装不了、但卸载必须收尾」的事——目前就是浏览器插件的 native host 注册。
;
; 为什么不交给主程序：卸载时主程序可能已经被删或被换掉，钩子跑在安装器的进程里，
; 是唯一还确定在位的时机。

; 卸载前清理：三个 Chromium 系浏览器 + Firefox 的 HKCU 根键，以及我们写的两份 manifest。
; 只删 io.vaultine.bridge 这一个子键，不碰同级其他 host。
!macro NSIS_HOOK_PREUNINSTALL
  DetailPrint "清理浏览器插件注册（native host）…"
  DeleteRegKey HKCU "Software\Google\Chrome\NativeMessagingHosts\io.vaultine.bridge"
  DeleteRegKey HKCU "Software\Microsoft\Edge\NativeMessagingHosts\io.vaultine.bridge"
  DeleteRegKey HKCU "Software\Chromium\NativeMessagingHosts\io.vaultine.bridge"
  DeleteRegKey HKCU "Software\Mozilla\NativeMessagingHosts\io.vaultine.bridge"
  Delete "$LOCALAPPDATA\Vaultine\native-host\io.vaultine.bridge.json"
  Delete "$LOCALAPPDATA\Vaultine\native-host\io.vaultine.bridge.firefox.json"
  RMDir "$LOCALAPPDATA\Vaultine\native-host"
  ; bridge.token 是 bridge 运行时生成的随机令牌（命名管道鉴权用），不属于安装文件，
  ; 但卸载后已没有人会读它，留着只是一个孤儿文件。
  Delete "$LOCALAPPDATA\Vaultine\bridge.token"
!macroend

; 卸载后收尾：补删模板漏掉的 WebView2Loader.dll，再把空目录一并删掉。
; tauri 的安装模板把这个 dll 当 WebView2 运行时附带文件单独拷贝，卸载清单里没有它，
; 实测卸载后目录里只剩这一个 dll（0.3.0 的验收记录当时写的是「整个目录被删除」，与实况不符）。
!macro NSIS_HOOK_POSTUNINSTALL
  Delete "$INSTDIR\WebView2Loader.dll"
  RMDir "$INSTDIR"
!macroend