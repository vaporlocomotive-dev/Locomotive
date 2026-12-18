# 내 라이브러리에서 보물찾기 (Steam Backlog × Metacritic)

[![CI](https://github.com/hvboq/Locomotive/actions/workflows/ci.yml/badge.svg)](https://github.com/hvboq/Locomotive/actions/workflows/ci.yml)

Steam 계정을 연결해 **한 번도 플레이하지 않은 게임(0분)**, **1시간 이하(또는 사용자 지정 시간) 플레이한 게임**, 그리고 **1년 이상(또는 사용자 지정 기간) 플레이하지 않은 게임**을 모아보고, 각 게임의 **메타크리틱(Metacritic) 점수·Steam 유저 평가·한국어 장르·지원 OS·KRW 가격·게임 개요**를 조회해 우선순위를 정리할 수 있는 웹 애플리케이션입니다.

## 아키텍처 요약

```text
React + TypeScript + Vite + Tailwind CSS v4  (frontend/)
        │  HTTP JSON + SSE (/api/metacritic/jobs/{job_id}/events)
        ▼
Rust + Axum + Reqwest + SQLx (SQLite)        (backend/)
        ├── Steam OpenID 2.0 로그인 & HMAC-SHA256 세션 쿠키
        ├── Steam Web API (ResolveVanityURL, GetPlayerSummaries, GetOwnedGames)
        ├── Steam Store API (appdetails + IStoreBrowseService 배치 유저 평가)
        └── SQLite 영구 캐시 (메타크리틱 30일 / 할인 1일 / 미보유 7일 / 프로필 1시간 TTL)
```

## 사전 준비

1. **Rust 툴체인** (`rustc`, `cargo`)
2. **Node.js & npm** (Node 24 권장 — 프론트엔드 테스트/빌드용)
3. **Steam Web API Key** ([Steam Dev API Key 발급 페이지](https://steamcommunity.com/dev/apikey)에서 무료 발급)
4. **Steam 프로필 공개 설정**: 보유 게임 목록을 조회하려면 Steam 프로필의 **프로필 수정 > 공개 설정 > 게임 세부 정보**가 `공개`로 설정되어 있어야 합니다.

> **참고 (데모 모드):** `STEAM_API_KEY`를 아직 발급받지 않았더라도 앱 내 **"데모 라이브러리로 체험하기"** 버튼을 누르면 실제 Steam AppID 25종(미플레이·1시간 이하·1년 이상 미접속 필터 적용 후 23종)을 대상으로 실시간 Metacritic 점수, Steam 한국어 유저 평가, OS, 가격 조회 및 SQLite 캐싱을 바로 체험할 수 있습니다.

## 개발 환경 실행 (Vite + Rust 분리 실행)

### 1. 백엔드 설정 및 실행

```bash
cd backend
cp .env.example .env
# .env 파일에 STEAM_API_KEY 와 SESSION_SECRET 을 입력하세요.
cargo run
```

기본 포트 `3001`에서 실행됩니다 (`http://127.0.0.1:3001`).

### 2. 프론트엔드 실행

새 터미널에서:

```bash
cd frontend
npm install
npm run dev
```

브라우저에서 `http://localhost:5173`으로 접속합니다. Vite 프록시가 `/api/*` 요청을 `http://127.0.0.1:3001`로 전달합니다.

## Docker 실행

```bash
cp .env.example .env
# .env 에 STEAM_API_KEY, SESSION_SECRET 입력 후:
docker compose up --build -d
```

컨테이너는 `http://localhost:3001`에서 프론트엔드 SPA와 Rust API를 단일 포트로 함께 서빙하며, SQLite 캐시 파일은 `./data/cache.db`에 영구 저장됩니다.

## 프로덕션 단일 바이너리(단일 포트) 실행

프론트엔드를 정적 빌드해 Rust 서버가 직접 서빙하도록 실행할 수 있습니다.

```bash
cd frontend
npm install
npm run build

cd ../backend
# .env 에서 PUBLIC_URL=http://localhost:3001 로 설정 (또는 실제 도메인)
PUBLIC_URL=http://localhost:3001 cargo run --release
```

빌드된 `frontend/dist`가 존재하면 백엔드가 자동으로 `http://localhost:3001/`에서 SPA를 함께 서빙합니다.

## 주요 기능

- **Steam 공식 로그인 (OpenID 2.0)** 및 **프로필 URL / 커스텀 ID / SteamID64 직접 조회** 지원
- **사용자 지정 탐색 기준**: 기본 `0분 / 60분 이하 / 365일 이상 미접속` 외에 `기준 설정`에서 환불 기준(2시간), 반년/2년 휴면 등 원하는 분·일수로 즉시 재조회
- **실시간 SSE 스트리밍 조회**: Steam Store API 호출 속도 제한(429)을 회피하기 위해 동시성 제어, 전역 쿨다운, 요청 간 간격(350ms)을 두고 메타크리틱·Steam 유저 평가·지원 OS·장르·가격·개요를 점진적으로 표시
- **SQLite 로컬 캐시**: 한 번 조회한 정보는 로컬 DB에 저장되어 재방문 시 즉시 표시 (할인 게임은 1일 단축 TTL 적용)
- **보물 인사이트 리포트**: 메타크리틱 점수 구간 분포, 잠든 상위 장르 TOP 6, 80점+ 미플레이 명작 가치 합계, Steam 85%+ 숨은 보물 분석 및 클릭 연동 필터링
- **필터 & 정렬 & URL 상태 동기화**: 시간대 탭, 제목·장르·개요 검색(`/` 단축키), 장르/가격(유료·무료·할인 중)/플랫폼(Windows·macOS·Linux)/점수 구간 필터, 메타크리틱·Steam 평가·가격·마지막 플레이·플레이시간·이름순 정렬, URL 공유·새로고침 상태 유지
- **보물찾기 도구**: 게임 상세 모달, 오늘의 보물 뽑기(명작 가중/완전 랜덤), 계정별 보물함·숨기기 관리(`localStorage` + 실행 취소 토스트), CSV/마크다운 내보내기

## 테스트 실행

```bash
# Rust 백엔드 포맷·린트·단위 및 HTTP/SSE 통합 테스트
cd backend
cargo fmt --check
cargo clippy --all-targets -- -D warnings
cargo test

# 프론트엔드 단위 테스트, 타입 체크 및 빌드
cd frontend
npm test
npx tsc --noEmit
npm run build
```

## 라이선스

[MIT](LICENSE)
