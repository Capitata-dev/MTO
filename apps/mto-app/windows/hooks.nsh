; Music Take-Out のインストーラーに足す手順（tauri.installer.conf.json の installerHooks）。
;
; MTO Link（AOA）でスマートフォンとつなぐには、そのあいだだけ USB 機器に WinUSB を付ける必要がある。
; それには管理者の権限がいるので、インストールのときに winusb-swap のサービスを 1 度だけ入れておく
; （third_party/winusb-swap の README）。サービスが受け付けるのは、このアプリの本体だけ。
; インストーラーはすべてのユーザー向け（Program Files）なので、管理者として動いている。

!define WINUSB_SWAP "$INSTDIR\winusb-swap\winusb-swap.exe"
!define WINUSB_SWAP_APP "MusicTakeOut"

; 入れ替える前に、動いているサービスを止める（止めないとファイルを置き換えられない）。
!macro NSIS_HOOK_PREINSTALL
  nsExec::Exec 'sc.exe stop winusb-swap-${WINUSB_SWAP_APP}'
  Pop $0
  Sleep 1000
!macroend

!macro NSIS_HOOK_POSTINSTALL
  nsExec::ExecToLog '"${WINUSB_SWAP}" install --app ${WINUSB_SWAP_APP} --allow "$INSTDIR\${MAINBINARYNAME}.exe"'
  Pop $0
!macroend

!macro NSIS_HOOK_PREUNINSTALL
  nsExec::ExecToLog '"${WINUSB_SWAP}" uninstall --app ${WINUSB_SWAP_APP}'
  Pop $0
!macroend
