# 내 라이브러리에서 보물찾기 (Steam Backlog × Metacritic)

[![CI](https://github.com/vaporlocomotive-dev/Locomotive/actions/workflows/ci.yml/badge.svg)](https://github.com/vaporlocomotive-dev/Locomotive/actions/workflows/ci.yml) [![CD](https://github.com/vaporlocomotive-dev/Locomotive/actions/workflows/cd.yml/badge.svg)](https://github.com/vaporlocomotive-dev/Locomotive/actions/workflows/cd.yml)

> **라이브 데모:** [https://vaporlocomotive.dev/treasure-hunter/](https://vaporlocomotive.dev/treasure-hunter/)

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
4. **Steam 프로필 공개 설정**: 보유 게임 목록을 조회하려면 Steam 프로필의 **프로필 수정 > 공개 설정 > 게임 세부 정보**가 `공개`로 설정되어 있어야 하며, 플레이 시간 기준 분류(0분·1시간 이하·미접속 기간)가 정상 동작하려면 하단의 **총 플레이 시간 비공개** 체크도 해제되어 있어야 합니다.

> **참고 (데모 모드):** `STEAM_API_KEY`를 아직 발급받지 않았더라도 앱 내 **"데모 라이브러리로 체험하기"** 버튼을 누르면 실제 Steam AppID 25종(미플레이·1시간 이하·1년 이상 미접속 필터 적용 후 23종)을 대상으로 실시간 Metacritic 점수, Steam 한국어 유저 평가, OS, 가격 조회 및 SQLite 캐싱을 바로 체험할 수 있습니다.

## 개발 환경 실행 (Vite + Rust 분리 실행)

### 1. 백엔드 설정 및 실행

```bash
cd backend
cp .env.example .env
# .env 파일에 STEAM_API_KEY 를 입력하세요. (로컬 개발에서는 SESSION_SECRET 을 비워두면 시작 시 임시 시크릿이 자동 생성됩니다.)
cargo run
```

기본 포트 `3001`에서 실행됩니다 (`http://127.0.0.1:3001`).

> **개발/운영 `.env` 분리:** Steam OpenID 콜백 URL은 `PUBLIC_URL`을 기준으로 생성(`{PUBLIC_URL}/api/auth/steam/callback`)되므로 개발과 운영 `.env`를 분리해 두어야 합니다.
> - **개발용**: `.env.example` (또는 `backend/.env.example`) → `PUBLIC_URL=http://localhost:5173`
> - **운영용**: `.env.production.example` → `PUBLIC_URL=https://내도메인/경로` (`https://` 사용 시 `Secure` 쿠키 자동 활성화)
> - 백엔드는 `ENV_FILE=/경로/.env`(단일 파일 지정) 또는 `APP_ENV=development|production`(`.env.{APP_ENV}` 우선 로드) 환경 변수를 지원하며, 프로세스/Compose 환경 변수가 항상 최우선입니다.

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
# .env 에 STEAM_API_KEY 입력 후 (로컬 테스트에서는 SESSION_SECRET 생략 가능):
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

## 프로덕션 배포 (Windows 홈서버 + Cloudflare Tunnel + GitHub Actions CD)

`docker-compose.prod.yml`과 `.github/workflows/cd.yml`을 사용해 Windows 홈서버(Docker Desktop + WSL2)에서 Cloudflare Tunnel로 안전하게 외부 공개하고 자동 배포할 수 있습니다.

### 1. `docker-compose.prod.yml` 구성 요약

- **앱 이미지**: `ghcr.io/vaporlocomotive-dev/locomotive` (`APP_IMAGE`로 다이제스트 고정 배포)
- **영구 볼륨**: SQLite 캐시(`/data/cache.db`)는 WSL2 ext4 네임드 볼륨 `locomotive_data:/data`에 저장됩니다. 컨테이너가 비루트 UID `10001`로 실행되므로 DB 백업을 수동 복원할 때는 `chown -R 10001:10001 /data`로 소유권을 맞춰야 합니다.
- **포트 바인딩**: `127.0.0.1:3001:3001`로 로컬호스트에만 바인딩되며, 외부 트래픽은 `cloudflared` 컨테이너를 통해서만 유입됩니다.

### 2. Cloudflare Zero Trust Tunnel 설정

Cloudflare Zero Trust 대시보드에서 터널을 생성하고 **Public Hostname**의 Service URL을 반드시 **`http://app:3001`** 로 지정하세요.

> **주의:** `cloudflared`는 별도 컨테이너로 실행되므로 `http://localhost:3001`로 지정하면 `cloudflared` 자기 자신을 가리켜 **502 Bad Gateway**가 발생합니다. 반드시 Compose 서비스 이름인 `http://app:3001`을 사용해야 합니다.

### 3. 서버 환경 변수 파일 (`C:\locomotive\.env`)

개발용 `.env`와 반드시 분리해 [`.env.production.example`](.env.production.example)을 기준으로 홈서버의 `C:\locomotive\.env`(또는 `DEPLOY_ENV_FILE`로 지정한 경로)에 아래 변수를 설정합니다.

```env
PUBLIC_URL=https://steam.example.com
STEAM_API_KEY=your_steam_web_api_key
SESSION_SECRET=your_random_64_hex_secret
TUNNEL_TOKEN=your_cloudflare_tunnel_token
```

### 4. Windows Self-Hosted Runner 및 GitHub Actions CD 설정

1. **Self-hosted runner 등록**: 홈서버에 라벨 `[self-hosted, windows, X64, locomotive]`로 runner를 등록하고, Docker Desktop/WSL 소켓에 접근할 수 있도록 **Docker와 동일한 Windows 사용자 세션**에서 실행합니다.
2. **GitHub 저장소 변수(Variables) 및 Environment**:
   - `DEPLOY_ENABLED=true`로 설정해야 `main` 브랜치 CI 성공 후 `deploy` 잡이 자동 실행됩니다.
   - 기본 `docker-compose.prod.yml` 외에 WSL2·다중 서비스 Compose 스택을 쓰는 경우 `DEPLOY_WSL_DISTRO`, `DEPLOY_PROJECT`, `DEPLOY_COMPOSE_FILE`, `DEPLOY_ENV_FILE`, `DEPLOY_SERVICE`, `DEPLOY_IMAGE_VAR`, `DEPLOY_PROXY_CONTAINER`, `DEPLOY_INTERNAL_HEALTH_URL`, `DEPLOY_HEALTH_URL` 변수로 재정의할 수 있습니다. `DEPLOY_PROXY_CONTAINER` 지정 시 컨테이너 안에 `nginx`가 있으면 자동으로 reload하고, Caddy 등 Docker DNS를 동적 해석하는 프록시 컨테이너는 reload를 건너뜁니다. 내부 헬스체크(`DEPLOY_INTERNAL_HEALTH_URL`)도 `curl` → `wget` 순으로 폴백하며, 둘 다 없으면 로그 후 건너뛰고 `DEPLOY_HEALTH_URL` 헬스체크에 의존합니다.
   - GitHub **Environments**에 `production` 환경을 만들고 배포 브랜치를 `main`으로 제한하는 것을 권장합니다.
3. **GHCR 패키지 가시성**: `ghcr.io/vaporlocomotive-dev/locomotive`가 Public이면 별도 설정 없이 pull 가능하며, Private으로 유지하는 경우 패키지 설정에서 이 저장소의 Actions 접근(`packages: read`)이 허용되어 있는지 확인하세요.
4. **공개 저장소 보안 주의**: 공개(Public) 저장소에 연결된 self-hosted runner는 보안에 민감합니다. `cd.yml`은 `main` 브랜치 푸시·수동 실행만 허용하도록 제한되어 있으며, `production` 환경 보호 규칙(브랜치 제한/승인)과 호스트 격리를 함께 유지하세요.

### 5. 서브패스(Subpath) 리버스 프록시 배포

단독 도메인 대신 `https://example.com/treasure-hunter/` 같은 **하위 경로(subpath)** 아래에 앱을 배치할 때는 아래 규칙을 지켜야 합니다.

- **상대 경로 에셋 (`base: './'`)**: 프론트엔드 Vite 빌드는 `base: './'`로 구성되어 있어 정적 에셋과 `./api/*` 호출이 현재 경로 기준으로 해석됩니다.
- **후행 슬래시(trailing slash) 리다이렉트 필수**: `/treasure-hunter`처럼 슬래시 없이 접근하면 상대 경로가 상위 경로(`/assets/...`, `/api/...`)로 잘못 해석되므로, 프록시에서 반드시 `/treasure-hunter` → `/treasure-hunter/`(308/301) 리다이렉트를 설정하세요.
- **경로 접두사(prefix) 제거 후 `:3001` 전달**: 백엔드는 루트(`/`)와 `/api/*`로 요청을 받으므로 프록시에서 `/treasure-hunter` 접두사를 제거해 백엔드(`app:3001`)로 전달해야 합니다.
- **`PUBLIC_URL`·CORS·Steam OpenID `realm`**: 운영 `.env`에 `PUBLIC_URL=https://example.com/treasure-hunter`를 설정하면 백엔드가 자동으로 `openid.return_to`를 `{PUBLIC_URL}/api/auth/steam/callback`으로, `openid.realm`을 **후행 슬래시가 포함된 Origin**(`https://example.com/`)으로 생성하며, CORS 허용 Origin도 **Origin 단위**(`https://example.com`)로 등록합니다.

```caddyfile
# Caddy 예시
redir /treasure-hunter /treasure-hunter/ 308
handle_path /treasure-hunter/* {
    reverse_proxy app:3001
}
```

```nginx
# Nginx 예시
location = /treasure-hunter {
    return 308 /treasure-hunter/;
}
location /treasure-hunter/ {
    proxy_pass http://app:3001/;
    proxy_set_header Host $host;
    proxy_set_header X-Forwarded-Proto $scheme;
    proxy_buffering off; # SSE 스트리밍용
}
```

## 주요 기능

- **Steam 공식 로그인 (OpenID 2.0)** 및 **프로필 URL / 커스텀 ID / SteamID64 직접 조회** 지원
- **사용자 지정 탐색 기준**: 기본 `0분 / 60분 이하 / 365일 이상 미접속` 외에 `기준 설정`에서 환불 기준(2시간), 반년/2년 휴면 등 원하는 분·일수로 즉시 재조회
- **실시간 SSE 스트리밍 조회**: Steam Store API 호출 속도 제한(429)을 회피하기 위해 동시성 제어, 전역 쿨다운, 요청 간 간격(350ms)을 두고 메타크리틱·Steam 유저 평가·지원 OS·장르·가격·개요를 점진적으로 표시
- **SQLite 로컬 캐시**: 한 번 조회한 정보는 로컬 DB에 저장되어 재방문 시 즉시 표시 (할인 게임은 1일 단축 TTL 적용)
- **보물 인사이트 리포트**: 메타크리틱 점수 구간 분포, 잠든 상위 장르 TOP 6, 80점+ 미플레이 명작 가치 합계, Steam 85%+ 숨은 보물 분석 및 클릭 연동 필터링
- **필터 & 정렬 & URL 상태 동기화**: 시간대 탭, 제목·장르·개요 검색(`/` 단축키), 장르/가격(유료·무료·할인 중)/플랫폼(Windows·macOS·Linux)/점수 구간 필터, 메타크리틱·Steam 평가·가격·마지막 플레이·플레이시간·이름순 정렬, URL 공유·새로고침 상태 유지
- **보물찾기 도구**: 보물 추천순(종합 점수) 정렬, Steam 85%+ 숨은 보물 필터, 게임 상세 모달 키보드 탐색(`←`/`→` 이전·다음, `B` 보물함, `H` 숨김, `ESC` 닫기), 사용자 지정 기준에 맞춘 동적 헤더·플레이시간·휴면 배지, 오늘의 보물 뽑기(명작 가중/완전 랜덤), 계정별 보물함·숨기기 관리(`localStorage` + 실행 취소 토스트 + JSON 백업/복원), CSV/마크다운 내보내기
- **캐시 관리 API**: 서버 시작 시 만료 캐시 자동 정리, 하단 푸터에서 캐시 통계 조회 및 수동 만료 캐시 정리(`/api/cache/stats`, `/api/cache/purge-expired`), 단건 캐시 조회(`/api/games/{app_id}`), 인증/통계 응답 `Cache-Control: no-store` 헤더 적용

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
