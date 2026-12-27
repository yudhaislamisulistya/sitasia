# Sitasia Security Architecture & Audit Checklist

This document summarizes the security controls verified during **Phase 6** across `apps/server`, `apps/desktop`, `apps/web`, and `extensions/browser-connector`.

---

## Verified Controls

### 1. Storage Path Sanitization & Deduplicated Blobs
- All local and S3 blob keys are strictly derived from a validated 64-character lowercase hexadecimal **SHA-256** digest (`validate_sha256_hex` in `apps/server/src/storage/mod.rs` and `apps/desktop/src-tauri/src/db/mod.rs`).
- Traversal payloads (`../../etc/passwd`, `../ab/cd`, null bytes, non-hex strings) are rejected before touching the filesystem or object store.
- Uploaded attachment filenames are stripped of directory separators, control characters, quotes, and `..` segments, and truncated to 200 characters before use in metadata or `Content-Disposition`.
- Writes use atomic temp-file creation + rename to prevent partial/corrupted blobs.

### 2. Upload MIME, Magic-Byte & Size Validation
- Both Server (`validate_attachment_upload`) and Desktop (`validate_desktop_attachment`) enforce:
  - Hard size ceiling (`MAX_UPLOAD_BYTES`, default `100 MiB`; checked during streaming on Server, pre-read `metadata().len()` in Desktop Watch Folder).
  - Explicit rejection of dangerous MIME types (`text/html`, `image/svg+xml`, `application/xhtml+xml`, `application/javascript`, `text/javascript`, `application/x-msdownload`, `application/x-executable`).
  - Magic-byte verification: PDFs require `%PDF-` within the first 1 KiB; PNG, JPEG, and WebP require valid binary signatures. Spoofed `.pdf` files and unknown `application/octet-stream` payloads are rejected with `400 Bad Request`.
- Attachment downloads set `X-Content-Type-Options: nosniff`, serving only PDFs and raster images (`png`/`jpeg`/`webp`) as `inline` and forcing `attachment` disposition for all other allowed types.
- Custom `.csl` XML uploads enforce a `2 MiB` limit and reject `<!DOCTYPE` and `<!ENTITY` declarations to prevent entity expansion / XXE issues.

### 3. Parameterized SQL & Safe FTS5 Queries
- Every PostgreSQL (`apps/server`) and SQLite (`apps/desktop`) query uses bound parameters (`$1..$N` / `?1..?N`). Dynamic SQL composition is restricted exclusively to static column constants and an internal allowlisted table-name match (`items`, `collections`, `tags`, `attachments`, `annotations`, `notes`).
- SQLite FTS5 user input passes through `sanitize_fts5_query`, stripping non-alphanumeric tokens and double-quoting each term as `"term"*` to prevent FTS5 operator injection.
- PostgreSQL search uses `websearch_to_tsquery('simple', $2)` (bound parameter) inside a CTE `UNION` over GIN-indexed `search_vector` columns.
- Verified with SQL injection and malformed FTS5 payloads in both `apps/server/tests/perf_tests.rs` and `apps/desktop/src-tauri/tests/perf_tests.rs`.

### 4. CORS, HTTP Security Headers & Local Bridge Origin Policy
- **Self-Hosted Server (`apps/server/src/routes/mod.rs`)**:
  - Defaults to strict same-origin when `CORS_ALLOWED_ORIGINS` is empty (no wildcard `Access-Control-Allow-Origin`).
  - Explicit origins in `CORS_ALLOWED_ORIGINS` are allowlisted verbatim; wildcard `*` is only active if explicitly configured.
  - Response security headers applied globally: `X-Content-Type-Options: nosniff`, `X-Frame-Options: DENY`, `Referrer-Policy: strict-origin-when-cross-origin`, and `Permissions-Policy: camera=(), microphone=(), geolocation=()`.
- **Desktop Local Bridge (`127.0.0.1:23119`, `apps/desktop/src-tauri/src/bridge/mod.rs`)**:
  - Binds exclusively to loopback (`127.0.0.1`).
  - Origin predicate permits only browser extension origins (`chrome-extension://`, `moz-extension://`, `safari-web-extension://`), Tauri origins (`tauri://localhost`), and `localhost` / `127.0.0.1` origins. Arbitrary web pages (e.g. `https://evil.example`) do not receive CORS allowance.

### 5. Authentication, Authorization & Rate Limiting
- Passwords hashed with **Argon2id** + CSPRNG salt.
- Access JWTs expire in **15 minutes**; refresh JWTs expire in **30 days** and are stored SHA-256 hashed with rotation/revocation on use.
- API keys (`sit_*`) are stored SHA-256 hashed and support expiration and revocation.
- All workspace routes enforce RBAC (`Viewer` / `Editor` / `Owner`) via `require_workspace_role`.
- Sliding-window rate limiter (`AUTH_RATE_LIMIT_PER_MIN`, default `60/min`) protects `/auth/register`, `/auth/login`, `/auth/refresh`, and `/auth/api-keys` creation, with bounded bucket eviction (`> 4096` keys) to guard against memory exhaustion.
- `TRUST_PROXY_HEADERS` defaults to `false`; `X-Forwarded-For` is ignored unless explicitly enabled behind a trusted reverse proxy.

### 6. Frontend XSS Protection
- `renderMarkdownWithLatex` (`apps/web/src/lib/utils/markdown.ts`) sanitizes `marked` HTML **before** restoring trusted KaTeX math fragments, stripping `<script>`, `<style>`, user `<svg>`, `<iframe>`, `<object>`, `<embed>`, `<form>`, `<base>`, `<meta>`, inline `on*=` handlers, and `javascript:` / `vbscript:` / `data:text/html` URIs.
- Automated XSS verification runs as part of `pnpm --filter @sitasia/web bench`.

### 7. Container Runtime Hardening
- Multi-stage `Dockerfile` produces a minimal `debian:bookworm-slim` runtime image running as a non-root user with an active `/api/v1/health` check.

---

## Production Hardening Checklist

- [ ] Replace default `JWT_SECRET` with at least 32 random bytes.
- [ ] Replace default `POSTGRES_PASSWORD` and keep PostgreSQL unexposed outside the Docker network.
- [ ] Terminate TLS (HTTPS) via Caddy, Nginx, or Traefik in front of `sitasia-server`.
- [ ] Set `TRUST_PROXY_HEADERS=true` **only** when the reverse proxy overwrites `X-Forwarded-For`.
- [ ] Set `ALLOW_REGISTRATION=false` on private single-user or lab deployments.
- [ ] Configure `CORS_ALLOWED_ORIGINS` only if hosting the frontend on a separate origin.
- [ ] Schedule automated backups of `sitasia_pgdata` and `sitasia_blobs` (or your S3 bucket).
