Unicode true
!include "MUI2.nsh"

Name "BiliMusic"
OutFile "${InstallerOut}"
InstallDir "$LOCALAPPDATA\Programs\BiliMusic"
InstallDirRegKey HKCU "Software\BiliMusic" "InstallDir"
RequestExecutionLevel user
SetCompressor /SOLID lzma

!ifndef VideoLicenseFile
!define VideoLicenseFile "..\licenses\VIDEO-LICENSES.txt"
!endif

!define MUI_ICON "BiliMusic.ico"
!define MUI_UNICON "BiliMusic.ico"
!insertmacro MUI_PAGE_LICENSE "${LicenseFile}"
!insertmacro MUI_PAGE_DIRECTORY
!insertmacro MUI_PAGE_INSTFILES
!insertmacro MUI_UNPAGE_CONFIRM
!insertmacro MUI_UNPAGE_INSTFILES
!insertmacro MUI_LANGUAGE "SimpChinese"
!insertmacro MUI_LANGUAGE "English"

Section "BiliMusic" Main
    SetShellVarContext current
    SetOutPath "$INSTDIR"
    File /oname=BiliMusic.exe "${DesktopBinary}"
    File /oname=LICENSE.txt "${LicenseFile}"
    File /oname=VIDEO-LICENSES.txt "${VideoLicenseFile}"
    File /oname=MEDIA-CONTROLS-LICENSE.txt "..\licenses\MEDIA-CONTROLS-LICENSE.txt"
    File /oname=LYRIC-CONVERSION-LICENSES.txt "..\..\..\mobile\assets\licenses\LYRIC-CONVERSION-LICENSES.txt"
    WriteUninstaller "$INSTDIR\Uninstall.exe"
    CreateShortCut "$SMPROGRAMS\BiliMusic.lnk" "$INSTDIR\BiliMusic.exe"
    WriteRegStr HKCU "Software\BiliMusic" "InstallDir" "$INSTDIR"
    WriteRegStr HKCU "Software\Microsoft\Windows\CurrentVersion\Uninstall\BiliMusic" "DisplayName" "BiliMusic"
    WriteRegStr HKCU "Software\Microsoft\Windows\CurrentVersion\Uninstall\BiliMusic" "DisplayVersion" "${ReleaseVersion}"
    WriteRegStr HKCU "Software\Microsoft\Windows\CurrentVersion\Uninstall\BiliMusic" "UninstallString" '"$INSTDIR\Uninstall.exe"'
    WriteRegStr HKCU "Software\Microsoft\Windows\CurrentVersion\Uninstall\BiliMusic" "DisplayIcon" "$INSTDIR\BiliMusic.exe"
    WriteRegDWORD HKCU "Software\Microsoft\Windows\CurrentVersion\Uninstall\BiliMusic" "NoModify" 1
    WriteRegDWORD HKCU "Software\Microsoft\Windows\CurrentVersion\Uninstall\BiliMusic" "NoRepair" 1
SectionEnd

Section "Uninstall"
    SetShellVarContext current
    Delete "$SMPROGRAMS\BiliMusic.lnk"
    Delete "$INSTDIR\BiliMusic.exe"
    Delete "$INSTDIR\LICENSE.txt"
    Delete "$INSTDIR\VIDEO-LICENSES.txt"
    Delete "$INSTDIR\MEDIA-CONTROLS-LICENSE.txt"
    Delete "$INSTDIR\LYRIC-CONVERSION-LICENSES.txt"
    Delete "$INSTDIR\Uninstall.exe"
    RMDir "$INSTDIR"
    DeleteRegKey HKCU "Software\Microsoft\Windows\CurrentVersion\Uninstall\BiliMusic"
    DeleteRegValue HKCU "Software\BiliMusic" "InstallDir"
    DeleteRegKey /ifempty HKCU "Software\BiliMusic"
SectionEnd
