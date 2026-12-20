# Security Policy / 보안 정책

## Supported Versions / 지원 버전

| Version | Supported |
| ------- | --------- |
| `main`  | Yes       |
| `0.1.x` | Yes       |

보안 패치는 `main` 브랜치와 최신 `0.1.x` 릴리스를 기준으로 제공됩니다.

## Reporting a Vulnerability / 취약점 제보

**공개 Issue나 Pull Request에 보안 취약점을 게시하지 마세요.**
Please **do not** report security vulnerabilities through public GitHub issues or pull requests.

Instead, use **GitHub Private Vulnerability Reporting**:

1. Open the repository's **Security** tab → **Advisories** → **Report a vulnerability** (or visit [New Security Advisory](https://github.com/vaporlocomotive-dev/Locomotive/security/advisories/new)).
2. Include a clear description of the issue, reproduction steps, affected component (`backend`, `frontend`, Docker/CD), and potential impact.

제보된 취약점은 확인 후 가능한 빠르게 검토하고 수정 및 공개 일정을 조율합니다.

## Secrets & Deployment Hygiene / 시크릿 및 배포 보안 수칙

- **`STEAM_API_KEY`**: Never commit `.env` files or embed your Steam Web API key in frontend code (`VITE_*`) or Docker images. Rotate the key immediately at [Steam Dev API Key](https://steamcommunity.com/dev/apikey) if exposed.
- **`SESSION_SECRET`**:
  - Local development: leave empty so the backend generates a fresh ephemeral secret on startup.
  - Production: always set a strong random value (e.g., `openssl rand -hex 32`) via a host-only `.env` file or secret manager, and keep dev/prod `.env` files strictly separated.
- **HTTPS & Reverse Proxy**: Serve production over `https://` (`PUBLIC_URL=https://...`) so session cookies automatically include the `Secure` attribute, and keep the app port bound to `127.0.0.1` behind your reverse proxy or Cloudflare Tunnel.
