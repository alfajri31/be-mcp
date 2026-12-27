# Rekap Implementasi MCP Session PostgreSQL pada be-mcp

## 1. Ringkasan

Pembahasan berfokus pada migrasi pengelolaan MCP session di project Rust `be-mcp` dari penyimpanan sementara di memori ke PostgreSQL. Tujuannya agar session ID dan project aktif tersimpan secara persisten, tidak hilang ketika server restart.

**Progress terakhir:** function PostgreSQL sudah ditulis di `project_session_service.rs`, tetapi penghapusan struct lama dan penyesuaian referensi di file lain belum dikonfirmasi. Keberhasilan `cargo check` juga belum dikonfirmasi.

## 2. Fondasi Konsep

### Apa itu MCP session?

MCP session adalah konteks komunikasi antara MCP Client (misalnya MiniAgent) dan MCP Server (`be-mcp`). Server dapat menggunakan session ID untuk mengaitkan permintaan dengan konteks tertentu, seperti project yang sedang dipilih.

### Mengapa menggunakan PostgreSQL?

Penyimpanan di memori hanya bertahan selama proses server berjalan. Jika server restart, data di memori hilang. PostgreSQL menyimpan data secara persisten.

Namun, penyimpanan di database saja belum menjamin session dapat dilanjutkan oleh client. Client juga harus menyimpan dan mengirim kembali header `Mcp-Session-Id`. Dukungan MiniAgent terhadap perilaku tersebut belum diverifikasi.

### Istilah Rust

- **Struct:** tipe data buatan sendiri untuk mengelompokkan data.
- **`impl`:** blok untuk mendefinisikan function dan method pada suatu tipe.
- **Associated function:** function di dalam `impl` tanpa parameter `self`; dipanggil dengan `NamaStruct::nama_function()`.
- **Instance method:** method yang menerima `&self` atau `&mut self`; dipanggil melalui instance.
- **`PgPool`:** pool koneksi PostgreSQL.
- **`Result<T, E>`:** hasil yang bisa berupa `Ok(T)` jika berhasil atau `Err(E)` jika gagal.

## 3. Alur Pembahasan

1. Target awal adalah menyimpan MCP session ID di PostgreSQL.
2. Ditemukan `src/services/project_session_service.rs` sudah memiliki `ProjectSessionStore` berbasis memori.
3. Implementasi lama menggunakan `HashSet<String>` untuk session ID dan `HashMap<String, String>` untuk project aktif. Keduanya dibungkus `Arc<RwLock<...>>`.
4. Function database ditambahkan ke dalam `impl ProjectSessionStore`.
5. Controller gagal menemukan function ketika memanggil `project_session_service::create_session(...)`, karena function saat itu masih berada di dalam `impl`.
6. Setelah struktur tersebut dibahas, disepakati bahwa `ProjectSessionStore` tidak diperlukan jika seluruh operasi session dipindahkan ke PostgreSQL.
7. Arah implementasi terakhir adalah menghapus struct in-memory dan meletakkan function database langsung di level module.

## 4. Implementasi yang Dibahas

File: `src/services/project_session_service.rs`

Bentuk akhir yang disarankan adalah function langsung di module, bukan di dalam `impl ProjectSessionStore`:

```rust
use sqlx::PgPool;
use uuid::Uuid;

pub async fn create_session(
    pool: &PgPool,
) -> Result<String, sqlx::Error> {
    let session_id = Uuid::new_v4().to_string();

    sqlx::query(
        r#"
        INSERT INTO mcp_sessions (session_id, expires_at)
        VALUES ($1, NOW() + INTERVAL '30 minutes')
        "#,
    )
    .bind(&session_id)
    .execute(pool)
    .await?;

    Ok(session_id)
}

pub async fn validate_session(
    pool: &PgPool,
    session_id: &str,
) -> Result<bool, sqlx::Error> {
    let result = sqlx::query(
        r#"
        UPDATE mcp_sessions
        SET last_activity_at = NOW(),
            expires_at = NOW() + INTERVAL '30 minutes'
        WHERE session_id = $1
          AND expires_at > NOW()
        "#,
    )
    .bind(session_id)
    .execute(pool)
    .await?;

    Ok(result.rows_affected() > 0)
}

pub async fn select_project(
    pool: &PgPool,
    session_id: &str,
    project_name: &str,
) -> Result<bool, sqlx::Error> {
    let result = sqlx::query(
        r#"
        UPDATE mcp_sessions
        SET project_name = $2,
            last_activity_at = NOW(),
            expires_at = NOW() + INTERVAL '30 minutes'
        WHERE session_id = $1
          AND expires_at > NOW()
        "#,
    )
    .bind(session_id)
    .bind(project_name)
    .execute(pool)
    .await?;

    Ok(result.rows_affected() > 0)
}

pub async fn get_project(
    pool: &PgPool,
    session_id: &str,
) -> Result<Option<String>, sqlx::Error> {
    let result = sqlx::query_scalar::<_, Option<String>>(
        r#"
        SELECT project_name
        FROM mcp_sessions
        WHERE session_id = $1
          AND expires_at > NOW()
        "#,
    )
    .bind(session_id)
    .fetch_optional(pool)
    .await?;

    Ok(result.flatten())
}
```

### Fungsi setiap function

- `create_session`: membuat UUID baru dan menyimpannya ke tabel `mcp_sessions`, dengan masa berlaku awal 30 menit.
- `validate_session`: memvalidasi session yang belum kedaluwarsa dan memperbarui aktivitas serta masa berlakunya.
- `select_project`: menyimpan project aktif untuk session yang masih berlaku.
- `get_project`: mengambil project aktif dari session yang masih berlaku.

### Pemanggilan dari controller

Jika function berada langsung di module:

```rust
let session_id = project_session_service::create_session(&app_state.pool)
    .await
    .expect("Failed to create MCP session");
```

Jika function masih berada di dalam `impl ProjectSessionStore`, pemanggilannya berbeda:

```rust
ProjectSessionStore::create_session(&app_state.pool).await;
```

`expect(...)` dapat digunakan sementara untuk pemeriksaan awal. Penanganan error yang lebih baik nantinya adalah mengembalikan HTTP response yang sesuai, bukan membuat aplikasi panic.

## 5. Masalah dan Solusi

### Error function tidak ditemukan

Pesan:

```text
error[E0425]: cannot find function `create_session` in module `project_session_service`
```

Penyebab: controller memanggil function di level module, padahal function saat itu didefinisikan di dalam `impl ProjectSessionStore`.

Solusi yang dipilih: pindahkan function ke level module, lalu panggil:

```rust
project_session_service::create_session(&app_state.pool).await
```

### Struct in-memory tidak lagi diperlukan

Kode lama:

```rust
#[derive(Clone, Default)]
pub struct ProjectSessionStore {
    sessions: Arc<RwLock<HashSet<String>>>,
    projects: Arc<RwLock<HashMap<String, String>>>,
}
```

Jika semua operasi session dan project aktif sudah memakai PostgreSQL, struct tersebut dapat dihapus. Import berikut juga dapat dihapus jika tidak digunakan lagi di file:

```rust
use std::collections::{HashMap, HashSet};
use std::sync::Arc;
use tokio::sync::RwLock;
```

### Warning import lain

Pernah muncul warning:

```text
warning: unused import: `self`
 --> src/services/oauth_authorize_code_service.rs:9:40
```

Warning tersebut bukan penyebab error `create_session`. Belum ada konfirmasi bahwa warning sudah dibersihkan.

## 6. Keputusan dan Status

### Keputusan

- PostgreSQL menjadi penyimpanan utama session dan project aktif.
- `ProjectSessionStore` berbasis `HashSet`/`HashMap` tidak lagi diperlukan setelah seluruh referensinya dimigrasikan.
- Function session diletakkan langsung di `project_session_service.rs`, di luar blok `impl`.
- Masa idle session yang dibahas adalah 30 menit.

### Belum terkonfirmasi

- Apakah `project_session_service.rs` sudah sepenuhnya diganti dengan function-level.
- Apakah `app_state.rs` masih memiliki field `project_sessions`.
- Apakah `main.rs` masih membuat `ProjectSessionStore`.
- Apakah file lain masih menggunakan `ProjectSessionStore`.
- Apakah migration tabel `mcp_sessions` sudah dibuat dan dijalankan.
- Apakah `cargo check` berhasil setelah perubahan.

## 7. Langkah Berikutnya

Kerjakan satu per satu:

1. Pastikan `project_session_service.rs` berisi function PostgreSQL langsung di level module dan tidak lagi memiliki `ProjectSessionStore`.
2. Periksa `src/app_state.rs`. Hapus import dan field `ProjectSessionStore` jika masih ada dan sudah tidak digunakan.
3. Periksa `main.rs`. Hapus inisialisasi `ProjectSessionStore` jika masih ada.
4. Cari seluruh referensi `ProjectSessionStore` di project dan sesuaikan.
5. Pastikan migration `mcp_sessions` tersedia dengan kolom `session_id`, `project_name`, `created_at`, `last_activity_at`, dan `expires_at`.
6. Jalankan:

```bash
cargo check
```

7. Jika masih error, tangani error pertama terlebih dahulu lalu jalankan kembali `cargo check`.

**Titik mulai sesi berikutnya:** periksa dan kirim isi `app_state.rs` sebelum mengubah file tersebut.
