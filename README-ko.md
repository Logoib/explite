<div align="center">

<img src=".github/readme/logo.svg" width="88" alt="">

# explite

[English](README.md) · **한국어**

**폴더 네 개를 한 화면에 펼쳐 놓는 가벼운 Windows 파일 탐색기**

설치 없이 `explite.exe` 하나로 실행합니다. 무료이고 광고가 없습니다.

[빠른 시작](#-빠른-시작) · [기능](#-기능) · [검색어](#-검색어-쓰는-법) · [단축키](#-단축키) · [라이선스](#-라이선스)

<picture><source media="(prefers-reduced-motion: reduce)" srcset=".github/readme/tour-ko-still.svg"><img src=".github/readme/tour-ko.svg" width="900" alt="explite 둘러보기. 화면 나누기, 칸마다 탭, 폴더 트리, 파일 검색, Spotlight 검색을 차례로 비춘다"></picture>

</div>

## 🚀 빠른 시작

1. [Releases](https://github.com/Logoib/explite/releases/latest)에서 `.zip` 파일을 내려받습니다.
2. 원하는 곳에 압축을 풀고 `explite.exe`를 실행합니다.

코드 서명이 없는 파일이라 처음 실행할 때 "Windows의 PC 보호" 창이 뜰 수 있습니다. **추가 정보 → 실행**을 누르세요.

처음 켜면 사용법 안내가 나오고, 오른쪽 위 `?` 버튼으로 언제든 다시 볼 수 있습니다.

## ✨ 기능

<table>
<tr>
<td width="50%" valign="top">
<picture><source media="(prefers-reduced-motion: reduce)" srcset=".github/readme/groups-ko-still.svg"><img src=".github/readme/groups-ko.svg" width="100%" alt="탭으로 그룹을 만들어 이름과 색을 정하고, 탭을 더 넣은 뒤 라벨을 누르면 탭 개수만 남기고 접힌다"></picture>
</td>
<td width="50%" valign="middle">
<b>크롬처럼 묶는 탭 그룹</b><br>
탭을 오른쪽 클릭해 그룹을 만들고 이름을 붙인 뒤 9가지 색 중 하나를 고릅니다. 그룹 라벨을 누르면 접혀서 탭 개수만 남고, 다시 누르면 펼쳐집니다.
</td>
</tr>
<tr>
<td valign="top">
<picture><source media="(prefers-reduced-motion: reduce)" srcset=".github/readme/tree-ko-still.svg"><img src=".github/readme/tree-ko.svg" width="100%" alt="폴더 트리를 스크롤하면 상위 폴더가 맨 위에 차례로 쌓인다"></picture>
<br><b>길을 잃지 않는 폴더 트리</b><br>
한참 내려가도 상위 폴더가 맨 위에 남습니다. 고정된 줄을 누르면 그 폴더로 이동합니다.
</td>
<td valign="top">
<picture><source media="(prefers-reduced-motion: reduce)" srcset=".github/readme/search-ko-still.svg"><img src=".github/readme/search-ko.svg" width="100%" alt="검색어 네 가지를 차례로 입력하면 맞는 파일만 남는다"></picture>
<br><b>이름만 알면 바로 찾는 검색</b><br>
<a href="https://www.voidtools.com">Everything</a>이 들어 있어 PC 전체를 빠르게 찾습니다. pdf, docx 같은 형식이나 수정한 날짜로도 거릅니다. 날짜는 오늘, 최근 7일처럼 고르거나 달력에서 기간을 정합니다.
</td>
</tr>
<tr>
<td valign="top">
<picture><source media="(prefers-reduced-motion: reduce)" srcset=".github/readme/anywhere-ko-still.svg"><img src=".github/readme/anywhere-ko.svg" width="100%" alt="다른 프로그램 위에 검색창이 떠서 파일을 찾는다"></picture>
<br><b>Spotlight 검색</b><br>
Mac의 Spotlight처럼, 다른 프로그램을 쓰다가도 <kbd>Ctrl</kbd>+<kbd>Alt</kbd>+<kbd>Space</kbd>를 누르면 그 위에 검색창이 뜹니다.
</td>
<td valign="top">
<picture><source media="(prefers-reduced-motion: reduce)" srcset=".github/readme/themes-ko-still.svg"><img src=".github/readme/themes-ko.svg" width="100%" alt="창 색이 13가지 테마로 차례로 바뀐다"></picture>
<br><b>색상 테마 13가지</b><br>
밝은 테마 5가지와 어두운 테마 8가지가 있고, Neo-Brutalism도 그중 하나입니다. 설정에서 바로 바꾸고, 탭 모서리도 둥글게나 각지게 고를 수 있습니다.
</td>
</tr>
</table>

- **우클릭 메뉴와 아이콘은 Windows 그대로**: 폴더 화면을 Windows에서 가져와 쓰던 메뉴가 똑같이 나옵니다.
- **WSL과 네트워크 폴더**: 주소를 넣으면 열립니다. 네트워크·클라우드 폴더는 설정에서 등록하면 검색도 됩니다. 첫 색인은 폴더가 많을수록 오래 걸립니다.
- **9개 언어**: 한국어, 영어, 일본어, 중국어(간체·번체), 프랑스어, 독일어, 스페인어, 이탈리아어

<details>
<summary><b>실제 화면 보기</b></summary>
<br>

위의 움직이는 그림은 설명하려고 새로 그린 것입니다. 실제 화면은 이렇습니다.

![네 칸으로 나눈 explite 창과 오른쪽 파일 검색](.github/readme/screenshot.png)

</details>

## 🔎 검색어 쓰는 법

| 입력 | 찾는 것 |
|---|---|
| `배관 해석` | 두 단어가 다 들어간 이름 |
| `배관 \| 해석` | 둘 중 하나라도 들어간 이름 |
| `배관 !초안` | "배관"은 있고 "초안"은 없는 이름 |
| `"배관 해석"` | 띄어쓰기까지 똑같은 문구 |
| `path:과제 배관` | 경로에 "과제", 이름에 "배관" |
| `*.dwg` | 확장자가 dwg인 파일 |

색인에 등록하지 않은 네트워크 폴더에서는 `|`와 `path:`를 쓸 수 없습니다.

## ⚡ 단축키

| 키 | 동작 |
|---|---|
| `Alt+1` ~ `Alt+4` | 1~4칸으로 나누기 |
| `Alt+방향키` | 옆 칸으로 이동 |
| `Ctrl+T` / `Ctrl+W` | 새 탭 / 탭 닫기 |
| `Ctrl+Shift+T` | 닫은 탭 다시 열기 |
| `Ctrl+B` | 폴더 트리 열고 닫기 |
| `Ctrl+Shift+F` | 파일 검색 |
| `Ctrl+L` | 주소창 |
| `Ctrl+Alt+Space` | 어디서나 검색 |

모두 설정에서 바꿀 수 있습니다.

<details>
<summary><b>설정 파일 위치와 지우는 방법</b></summary>
<br>

- 설정: `%APPDATA%\explite`
- 검색 색인과 Everything: `%LOCALAPPDATA%\explite`

"Windows 시작 시 실행"을 켰다면 먼저 설정에서 끄세요. 그다음 트레이에서 explite를 종료하고 `explite.exe`와 위 두 폴더를 지우면 됩니다.

</details>

## 🛠 직접 빌드하기

Windows에 [Rust](https://rustup.rs)(MSVC)를 설치하고 저장소 폴더에서 실행하세요.

```
cargo build --release
```

`target\release\explite.exe`가 생깁니다.

## 📄 라이선스

explite는 [MIT 라이선스](LICENSE)로 공개합니다. 실행 파일에 든 Everything과 라이브러리의 라이선스는 [THIRD-PARTY-NOTICES.txt](THIRD-PARTY-NOTICES.txt)에 모았습니다. 실행 파일을 나눠 줄 때는 이 두 파일도 함께 넣어 주세요.

voidtools와는 관계없는 개인 프로젝트입니다.
