# 킨들 추출

Microsoft Store Kindle 도서를 추출하고 Calibre 변환, 제목 번역, PDF/DOCX 이미지 추출을 수행하는 Windows 데스크톱 앱입니다.

## 실행 방법

1. `dist/` 폴더의 `실행 파일.bat`을 실행합니다. (`app/kindle-extractor.exe`가 없으면 최신 릴리즈를 받아옵니다.)
2. `환경 설정`에서 Kindle Content 폴더 경로를 확인하고, 제목 번역을 쓰려면 Google AI Studio API 키를 추가한 뒤 `키 확인`을 누릅니다.
3. `킨들 추출` 탭에서 원하는 도서를 체크하고 `선택 항목 추출`을 누릅니다.

## 주의사항

- Windows 사용자 이름이나 프로그램 경로에 한글이 포함된 환경에서는 추출 엔진 오류가 발생할 수 있습니다. 영문 사용자 계정 또는 한글이 없는 경로에서 실행하는 것을 권장합니다.
- 추출 엔진(`dedrm_exe/MS_KINDLE_*.exe`)은 [Satsuoni/DeDRM_tools](https://github.com/Satsuoni/DeDRM_tools)에서 가져온 실행 파일입니다.

## 빌드

```powershell
cargo test
cargo build --release
```
