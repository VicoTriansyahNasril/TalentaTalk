# apps/admin

Dashboard admin TalentaTalk (React 19 + TypeScript + Vite + MUI).

- `npm ci` lalu `npm run dev` → http://localhost:5174 (API di `VITE_API_URL`, default http://localhost:8200)
- `npm run typecheck`, `npm run lint`, `npm test`, `npm run build`
- `npm run gen:api` membuat ulang `src/api/schema.d.ts` dari `contracts/openapi.json`
  (memakai toolchain terpisah di `scripts/gen-api` karena openapi-typescript butuh TypeScript 5)
