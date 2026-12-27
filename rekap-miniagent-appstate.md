# Rekap Project MiniAgent Rust — Integrasi AppState ke Axum

**Level:** Junior Practice  
**Cakupan:** Pembahasan yang tersedia hingga error terakhir pada `axum::serve()`.

## 1. Ringkasan

Project MiniAgent menggunakan Rust, Axum, dan PostgreSQL. Pembahasan ini berfokus pada perubahan agar aplikasi menggunakan satu struktur `AppState` untuk membagikan kebutuhan bersama, seperti koneksi database, konfigurasi SSH project, dan penyimpanan pilihan project per session MCP.

Tujuan akhirnya adalah membuat router dan seluruh handler menggunakan tipe state yang konsisten, lalu menjalankan server melalui `axum::serve()`.

## 2. Fondasi Konsep

### Apa itu application state?

Application state adalah data yang dibutuhkan oleh beberapa bagian aplikasi saat menangani request.

Contohnya, controller token membutuhkan koneksi database. Controller MCP nantinya juga membutuhkan konfigurasi SSH dan informasi project yang dipilih oleh session.

Daripada mengirim beberapa objek secara terpisah, kebutuhan tersebut dapat dikelompokkan dalam satu struct bernama `AppState`.

### `PgPool`

`PgPool` adalah kumpulan koneksi ke PostgreSQL yang dapat digunakan ulang oleh aplikasi.

### `AppState`

Struktur yang dibahas:

```rust
use sqlx::PgPool;

use crate::config::project_ssh::ProjectRegistry;
use crate::services::project_session_service::ProjectSessionStore;

#[derive(Clone)]
pub struct AppState {
    pub pool: PgPool,
    pub project_registry: std::sync::Arc<ProjectRegistry>,
    pub project_sessions: ProjectSessionStore,
}
```

| Field | Fungsi |
|---|---|
| `pool` | Koneksi database PostgreSQL |
| `project_registry` | Daftar konfigurasi SSH project |
| `project_sessions` | Penyimpanan project aktif berdasarkan session MCP |

### `Arc`

`Arc<T>` berarti *atomic reference counting*. Secara sederhana, `Arc` memungkinkan beberapa bagian program memiliki kepemilikan bersama atas data yang sama.

Contoh:

```rust
Arc::new(project_registry)
```

`Arc` membagikan handle/referensi ke data, bukan menggandakan seluruh isi registry setiap kali handle di-clone. Tujuan utamanya adalah shared ownership yang aman, bukan mempercepat proses secara langsung.

### State pada Axum

- `State<AppState>`: handler meminta `AppState`.
- `State<PgPool>`: handler meminta `PgPool`.
- `Router<AppState>`: router masih membutuhkan state bertipe `AppState`.
- `Router<()>`: router tidak lagi membutuhkan state tambahan.
- `Router` tanpa parameter generic setara dengan `Router<()>`.

`with_state(...)` digunakan untuk memberikan state kepada router. Router yang sudah lengkap state-nya dapat dijalankan oleh `axum::serve()`.

## 3. Alur Pembahasan

1. Router awal menerima `PgPool`.
2. Kita memperkenalkan `AppState` untuk mengelompokkan `PgPool`, `ProjectRegistry`, dan `ProjectSessionStore`.
3. `oauth_token_controller::token` diarahkan agar menerima `State<AppState>`, lalu mengambil database melalui `app_state.pool`.
4. `routes/mod.rs` diubah agar menerima `AppState` dan meneruskannya melalui `.with_state(app_state)`.
5. `main.rs` diarahkan untuk membuat `AppState`, kemudian mengirimkannya ke `routes::app_routes`.
6. Muncul beberapa error karena masih ada handler yang menggunakan `PgPool`, sementara router utama sedang disusun untuk menggunakan `AppState`.
7. Error terakhir menunjukkan router yang dikirim ke `axum::serve()` masih bertipe `Router<AppState>`.

## 4. Implementasi yang Dibahas

### `src/routes/mod.rs`

Arah bentuk fungsi yang dituju:

```rust
pub fn app_routes(app_state: AppState) -> Router {
    // definisi route

    Router::new()
        // route lainnya
        .with_state(app_state)
}
```

Pada kode yang dibagikan, middleware bearer masih menerima pool secara terpisah:

```rust
.route_layer(middleware::from_fn_with_state(
    app_state.pool.clone(),
    require_bearer,
));
```

Hal ini dapat digunakan jika `require_bearer` memang membutuhkan `PgPool`. State middleware dan state handler route tidak harus selalu sama.

### `src/controllers/oauth_token_controller.rs`

Sebelumnya:

```rust
use sqlx::PgPool;

pub async fn token(
    State(pool): State<PgPool>,
    Form(request): Form<OAuthTokenRequest>,
) -> impl IntoResponse {
```

Perubahan yang diarahkan:

```rust
use crate::app_state::AppState;

pub async fn token(
    State(app_state): State<AppState>,
    Form(request): Form<OAuthTokenRequest>,
) -> impl IntoResponse {
    let pool = &app_state.pool;

    // proses token selanjutnya
}
```

Pemanggilan service database menggunakan `pool`:

```rust
exchange_authorization_code(
    pool,
    &request.code,
    &request.client_id,
    &request.redirect_uri,
    &request.resource,
    &request.code_verifier,
)
.await;
```

### `src/main.rs`

Sebelumnya:

```rust
let app = routes::app_routes(pool.clone());
```

Perubahan yang diarahkan:

```rust
let app_state = AppState {
    pool: pool.clone(),
    project_registry: Arc::new(project_registry),
    project_sessions: ProjectSessionStore::default(),
};

let app = routes::app_routes(app_state);
```

Import yang diperlukan:

```rust
use std::sync::Arc;
use crate::app_state::AppState;
use crate::services::project_session_service::ProjectSessionStore;
```

Pastikan module `app_state` juga dideklarasikan di root module, misalnya dengan `mod app_state;`, sesuai susunan project.

### Menjalankan server

Baris ini tetap digunakan:

```rust
axum::serve(listener, app)
    .await
    .expect("Server failed");
```

Yang perlu dipastikan adalah `app` bertipe router yang state-nya sudah lengkap (`Router<()>`).

## 5. Masalah dan Solusi

### Error 1 — `.with_state(app_state)`

```text
expected Pool<Postgres>, found AppState
```

Makna: tipe state yang dibutuhkan oleh router/handler masih mengarah ke `PgPool`, sedangkan yang diberikan adalah `AppState`.

### Error 2 — route `/authorize/login`

```text
expected MethodRouter<AppState>,
found MethodRouter<Pool<Postgres>>
```

Makna: handler `oauth_authorize_controller::login` masih menggunakan state `PgPool`, sedangkan router mengharapkan `AppState`.

File `oauth_authorize_controller.rs` belum diperiksa dalam pembahasan yang tersedia.

### Error 3 — pemanggilan `app_routes` di `main.rs`

```text
expected AppState, found Pool<Postgres>
```

Makna: fungsi `app_routes()` sudah meminta `AppState`, tetapi pemanggil masih mengirim `pool.clone()`.

Solusi yang diarahkan: buat `AppState` di `main.rs`, lalu kirim `app_state` ke `app_routes()`.

### Error 4 — `axum::serve()`

```text
Serve<tokio::net::TcpListener, Router<AppState>, _> is not a future
```

Makna: router yang diberikan ke `axum::serve()` masih membutuhkan state.

Perubahan yang diarahkan adalah menggunakan return type:

```rust
pub fn app_routes(app_state: AppState) -> Router
```

dan tetap memberikan state dengan:

```rust
.with_state(app_state)
```

**Catatan:** solusi ini belum terverifikasi dengan hasil `cargo check`. Tipe state seluruh handler perlu diperiksa agar benar-benar konsisten.

## 6. Keputusan dan Progress Terakhir

### Sudah dibahas

- [x] Memperkenalkan `AppState`.
- [x] Memahami fungsi `PgPool`.
- [x] Memahami fungsi `Arc` sebagai shared ownership.
- [x] Memahami perbedaan `Router<AppState>` dan `Router<()>`.
- [x] Mengarahkan `oauth_token_controller` untuk memakai `State<AppState>`.
- [x] Mengarahkan `main.rs` untuk membuat dan mengirim `AppState`.
- [x] Memastikan baris `axum::serve(listener, app)` tetap digunakan setelah router siap.

### Belum terkonfirmasi selesai

- [ ] Periksa `src/controllers/oauth_authorize_controller.rs`, terutama fungsi `login`.
- [ ] Periksa handler lain pada router utama yang mungkin masih menggunakan `State<PgPool>`.
- [ ] Periksa kebutuhan state pada middleware `require_bearer`.
- [ ] Pastikan `routes::app_routes()` benar-benar menghasilkan `Router<()>`.
- [ ] Jalankan `cargo check` sampai berhasil.
- [ ] Jalankan server dan uji endpoint.

## 7. Langkah Berikutnya

Langkah berikutnya adalah memeriksa isi:

```text
src/controllers/oauth_authorize_controller.rs
```

Fokus pertama pada fungsi `login`, karena route tersebut sebelumnya menghasilkan error `MethodRouter<Pool<Postgres>>`.

Lakukan perubahan satu file pada satu waktu, lalu jalankan:

```bash
cargo check
```

Gunakan error terbaru dari compiler sebagai petunjuk untuk langkah berikutnya.

## 8. Kesimpulan

`AppState` menjadi wadah kebutuhan bersama aplikasi. Handler mengambil data yang diperlukan melalui extractor `State<T>`. Setelah semua handler dan router memiliki tipe state yang sesuai, state diberikan melalui `.with_state(app_state)`, kemudian router siap dijalankan menggunakan `axum::serve()`.

**Status terakhir:** belum ada bukti bahwa `cargo check` sudah berhasil. Beberapa perubahan masih berupa arahan dan perlu diverifikasi pada source code aktual.
