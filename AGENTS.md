# Backend — Agent Guide

Rust 2024 · Axum 0.8 · SeaORM 2.0 · PostgreSQL · JWT (HS256) · Argon2

## Commands

Run from `my_retreat_nest_be/`.

| Task | Command |
|---|---|
| Run (dev) | `cargo run --bin my_retreat_nest` |
| Auto-reload | `cargo watch -x run` |
| Format touched files | `rustfmt --edition 2024 <paths>` |
| Lint | `cargo clippy --all-targets` |
| Tests | `cargo test` |
| Build | `cargo build` |
| Apply migrations | `sea-orm-cli migrate up` |
| New migration | `sea-orm-cli migrate generate <name>` |
| Regenerate entities | `sea-orm-cli generate entity -o src/entities` |

The server requires a populated `.env`; copy `example.env` and fill it in. Never read or commit `.env`.

**Baseline:** `cargo fmt --check` reports diffs across the repo and `cargo clippy --all-targets` emits pre-existing warnings (49 at the time of writing). Format only files you change and don't clean up unrelated code.

## Layout

```text
src/
├── main.rs / lib.rs      # entry point; router assembly
├── env.rs                # required env vars (lazy static)
├── state.rs              # AppState: DB pool + mailer
├── routes/               # one module per resource, each exports *_router()
├── serializers/          # request/response DTOs + validation
├── entities/             # SeaORM-generated entities (do not hand-edit)
├── entities_helper/      # re-exports with clean type aliases
├── utils/
│   ├── extractors/auth.rs
│   ├── middlewares/panic.rs
│   ├── jwt.rs, password.rs, response.rs, storage.rs, mail.rs, tenant.rs
│   └── macros.rs
migration/                # SeaORM migration crate
uploads/                  # runtime image storage (gitignored)
```

## Request lifecycle

1. Handler in `routes/<resource>.rs` extracts `State<AppState>`, auth, path/query, and `Json`/`Multipart`.
2. Validate with `validator::Validate` on the serializer; map errors with `to_error_response`.
3. Query/update via SeaORM entities from `entities_helper`.
4. Return `CustomResponse::<Data, Meta>::builder(data)...build()`.
5. Register the route in that module's `*_router()` and merge it in `src/lib.rs`.

Canonical response:

```rust
CustomResponse::<ReadRetreatSerializer, ()>::builder(serializer)
    .message("Retreat fetched.")
    .status_code(StatusCode::OK)
    .build()
```

Errors: `to_error_response(e, status)` or `to_error_response_with_message("...", status)`.

## Auth and tenancy

- `AuthUser` — normal portal; rejects other `login_type`s.
- `AuthAdmin` — admin portal; also requires an `admin_users` row.
- `AuthRetreatUser` — retreat portal; requires a `retreat_users` row.
- `AuthUserOrAdmin`, `AuthAdminOrRetreatUser` — combined access for shared resources.
- `AuthPrincipal` — normal user, admin, or retreat staff; use `ensure_retreat_membership(db, &principal, retreat_id)` in every retreat-scoped handler. Admins bypass; non-members get 403.
- `OptionalAuthPrincipal` — for public reads that expose drafts to admins/staff. A missing header is anonymous; an invalid token is rejected so the client can refresh. Pair it with `ensure_retreat_readable` (`utils/visibility.rs`), which returns `404` for a draft/missing retreat. Public list/detail handlers must not trust `?is_published=`.
- Team management also calls `ensure_team_manager(membership)` (owner/manager only).
- Tenant slug resolution lives in `utils/tenant.rs`; `GET /retreats/validate/` is header-based and returns only published retreats.

## Security

Read [`../docs/security.md`](../docs/security.md) before changing auth, tenancy, uploads, public serializers, headers, or deployment. The PR gate is [`../docs/security-checklist.md`](../docs/security-checklist.md).

- Every data handler names an auth extractor. `State` + `Path` alone is a red flag.
- `AuthAdminOrRetreatUser` proves the portal, not the object. Call `ensure_retreat_membership` for every retreat-scoped handler, including subresources and images.
- Self-or-admin routes compare the authenticated `user_id` with the path/body ID.
- Public serializers exclude email, phone, password hashes, reset tokens, and draft-only fields. Need a public display name? Add a dedicated field (see `user_name` on reviews) instead of opening `ReadUserSerializer`.
- Public retreat/blog reads force `is_published=true`; do not rely on the frontend to add the filter.
- Uploads validate extension + MIME + magic bytes + size in `utils/uploads.rs`; never `unwrap()` file I/O.
- Return generic 5xx errors with a correlation ID; 4xx messages stay user-facing. Full details are logged.
- CORS is an allowlist in `utils/cors.rs` (`APP_URL` + `ROOT_DOMAIN` tenants); add origins there, never `Any`.
- Passwords use a random per-password salt and OWASP Argon2id parameters in `utils/password.rs`. Do not reintroduce a global `PASSWORD_SALT`.
- Signup and password reset enforce 12–128 characters through `utils/validation.rs`. Refresh tokens are tracked in `refresh_sessions` and rotate on every use; logout and password reset revoke server-side.

## Data and migrations

- Change schema only through a new migration in `migration/`; never edit an applied one.
- After `sea-orm-cli migrate up`, regenerate entities and re-export any new types in `entities_helper`.
- `created_at`/`updated_at` are maintained by a PostgreSQL trigger; don't set them manually.
- Use the macros in `utils/macros.rs`: `set_fields!` (PATCH), `set_active_model_fields!` (POST), `map_fields!` (model → serializer).
- Pagination: list handlers take a filter struct implementing `Paginate` (or `Query<Pagination>`); `?page=&page_size=` defaults to 1/10, and `PaginationMeta { total, total_pages, page_size, page }` goes in `meta`.

## Gotchas

- `env::ENV` is a `Lazy` that panics at startup if a variable is missing. When adding one, update `env.rs` **and** `example.env`.
- `src/entities/` is generated; schema edits belong in migrations, not entities.
- Tests are sparse and inline (`#[cfg(test)]`). Add unit tests next to the logic you change.
- CORS is an allowlist in `utils/cors.rs`; add new production origins there, never `Any`.
- Admin and retreat users are ordinary `users` rows with a portal-specific membership row; there is no separate admin password table.
- Public reads must force `is_published=true` in the handler. The frontend filter is not an authorization control.
- `FEATURES.md` is a historical overview and may be stale. Routes and serializers are the source of truth.

## Definition of done

- Files you touched are formatted with `rustfmt`; unrelated files are untouched.
- `cargo clippy --all-targets` has no new warnings.
- `cargo test` passes.
- `cargo build` succeeds.
- For route changes: start the server and smoke the endpoint with `curl`, including the error path.
- For schema changes: the migration applies cleanly and entities are regenerated.
- For auth/tenancy changes: the authorization matrix in `docs/security.md` §9 passes for anonymous, self, other user, retreat staff, and admin.
- No new critical/high security finding is left unrecorded in the risk register.

## Read next

- `backend-dev` skill — [`../.opencode/skills/backend-dev/SKILL.md`](../.opencode/skills/backend-dev/SKILL.md)
- `../docs/api-contract.md`
- `../docs/auth-and-tenancy.md`
- `../docs/security.md`
- `../docs/security-checklist.md`
- `../docs/architecture.md`
- `../docs/backend-playbooks.md`
