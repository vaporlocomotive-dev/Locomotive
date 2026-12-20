## Summary / 변경 요약

<!-- 변경 목적과 핵심 내용을 간결하게 작성해 주세요. -->

- Related issue: #

## Changes / 주요 변경 사항

-

## Verification / 검증 체크리스트

### Backend (`backend/`)
- [ ] `cargo fmt --check`
- [ ] `cargo clippy --all-targets -- -D warnings`
- [ ] `cargo test`

### Frontend (`frontend/`)
- [ ] `npm test`
- [ ] `npx tsc --noEmit`
- [ ] `npm run build`

### Config, Docs & Deployment
- [ ] 환경 변수 변경 시 `.env.example`, `.env.production.example`, `backend/.env.example`, `README.md`를 함께 업데이트함 (시크릿 미포함 확인)
- [ ] 라우팅·에셋·인증·CORS 변경 시 서브패스 리버스 프록시(`base: './'`, `PUBLIC_URL`, trailing slash, OpenID `realm`) 동작을 확인함
