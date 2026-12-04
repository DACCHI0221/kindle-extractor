# 업데이트 로그

## v1.0.4
- PDF의 `/Pages /Kids` 또는 페이지 `/Resources`가 간접 참조(indirect reference)인 경우(Calibre 변환 PDF 등) 이미지가 0장으로 나오던 문제 수정.
- `FlateDecode`+`DCTDecode` 복합 필터와 1-bit 흑백 PDF 이미지 추출 지원 추가.

## v1.0.3
- 관리자 권한 실행 환경(Windows UIPI)에서 탐색기 파일 드래그 앤 드롭이 차단되던 문제를 Win32 `WM_DROPFILES` 및 메시지 필터 허용 처리로 수정.
- 이미지 추출 탭에 폴더를 드래그 앤 드롭해도 내부 PDF/DOCX 파일을 자동 수집하도록 지원.

## v1.0.2
- 시작 시 GitHub `dedrm_exe`에 새 `MS_KINDLE_*.exe` 엔진이 있으면 상단 업데이트 배너와 `업데이트` 탭 알림 점을 표시.
- 배너에서 `지금 받기`로 누락 엔진을 바로 다운로드할 수 있으며, 더 최신 엔진이 설치되면 선택 엔진을 자동 전환.

## v1.0.1
- 알림·종료 확인·제목 수정 모달 크기를 내용에 맞게 축소하고 `Esc` 닫기를 지원.
- Calibre 변환 시 선택한 도서만 변환하도록 제한하고, `stderr` 파이프를 비동기로 비워 장시간 변환 시 멈춤 방지.
- 변환 진행 중에도 상단 버튼에서 `변환 중단` 가능하도록 수정.
- `GitHub 동기화` 버튼으로 수동 동기화 시 원격 `models.json` 기준으로 모델 목록 재설정 지원.
- 로그 파일 저장 시 Kindle RSA 개인키 및 비밀 토큰 마스킹 추가, 로그 창 렌더링 가상화 적용.

## v1.0.0
- Windows용 킨들 추출 정식 버전.
- Microsoft Store Kindle 폴더 자동 탐색 및 `*_EBOK` 목록 스캔, `amazon.co.jp` 원제 조회 지원.
- `C:\Users\Public\Documents\kindle_temp` 경유 `MS_KINDLE_*.exe` 추출 및 실시간 로그 출력 지원.
- Gemini 제목 배치 번역, 다중 API 키 429 로테이션, 우선순위 모델 목록(`models.json` 동기화) 지원.
- 추출 후 Calibre 자동 변환, `기존 파일 유지` 및 `번역 제목으로 파일명 저장` 옵션 지원.
- PDF/DOCX 내장 이미지 추출(`Ctrl+V` 파일 붙여넣기, 드래그 앤 드롭) 지원.
- GitHub 릴리즈 업데이트 및 `dedrm_exe` 원격 엔진 동기화 지원.
