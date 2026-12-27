# Rekap: MCP Session PostgreSQL dan Reconnect ChatGPT pada be-mcp

## 1. Ringkasan

Pembahasan melanjutkan implementasi MCP session pada server Rust `be-mcp`. Fokusnya:

1. Memindahkan penyimpanan session dari memori (`HashMap`/`HashSet`) ke PostgreSQL.
2. Memahami mengapa setelah MiniAgent/ChatGPT Disconnect lalu Connect kembali, server tampaknya tidak menerima `initialize` lagi.

**Status terakhir:** kode migrasi session sedang dirapikan. Belum ada bukti log yang memastikan apakah reconnect mengirim `initialize`, request lain, atau tidak mengirim request sama sekali.

## 2. Fondasi Konsep

### MCP Client dan MCP Server

- **MCP Client:** aplikasi yang menggunakan tools dari server. Dalam pembahasan ini, client adalah konektor ChatGPT/MiniAgent.
- **MCP Server:** aplikasi yang menyediakan tools. Dalam pembahasan ini, server adalah `be-mcp`.
- **MCP session:** konteks komunikasi yang dapat mengaitkan beberapa request, misalnya dengan project aktif.

### Apa fungsi `initialize`?

`initialize` adalah request untuk memulai negosiasi/inisialisasi MCP. Dalam implementasi Streamable HTTP yang menggunakan session ID, server dapat mengembalikan header `Mcp-Session-Id`.

### Apa arti reconnect?

Reconnect berarti client menyambungkan kembali komunikasi. Reconnect tidak otomatis berarti `initialize` harus dikirim ulang. Perilakunya bergantung pada protokol, versi MCP, transport, dan implementasi client.

Jika client ingin melanjutkan session berbasis ID, client harus menyimpan dan mengirim kembali ID tersebut sesuai protokol yang digunakan. Menyimpan ID di database server saja tidak membuat client otomatis menggunakannya kembali.

## 3. Migrasi Penyimpanan Session

### Implementasi lama: penyimpanan di memori

File: `src/services/project_session_service.rs`

Struct lama:

```rust
#[derive(Clone, Default)]
pub struct ProjectSessionStore {
    sessions: Arc<RwLock<HashSet<String>>>,
    projects: Arc<RwLock<HashMap<String, String>>>,
}
```

Fungsinya:
- `sessions`: menyimpan daftar session ID di RAM menggunakan `HashSet`.
- `projects`: menghubungkan session ID dengan project aktif menggunakan `HashMap`.
- `Arc<RwLock<...>>`: memungkinkan data dibagikan dan diakses secara aman antar-task.

Kekurangannya: data memori hilang ketika proses server berhenti atau restart.

### Implementasi yang diarahkan: PostgreSQL

Keputusan pembahasan adalah menjadikan tabel `mcp_sessions` sebagai penyimpanan session dan project aktif. Jika semua pemanggil sudah dimigrasikan, struct `ProjectSessionStore` dan import yang hanya dipakai olehnya dapat dihapus.

Function yang dibahas:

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

Keterangan:
- `create_session`: membuat UUID dan menyimpannya ke database.
- `validate_session`: memeriksa session yang belum kedaluwarsa dan memperbarui aktivitas serta expiry.
- `select_project`: menyimpan project aktif untuk session.
- `get_project`: mengambil project aktif.

Masa idle session yang dibahas adalah 30 menit.

## 4. Perbedaan Function di Rust

Kode sempat menempatkan `create_session` di dalam:

```rust
impl ProjectSessionStore {
    pub async fn create_session(pool: &PgPool) -> Result<String, sqlx::Error> {
        // ...
    }
}
```

Karena tidak memiliki parameter `self`, function tersebut adalah **associated function**, bukan instance method.

Perbedaannya:

```rust
// Function langsung di module:
project_session_service::create_session(&app_state.pool).await;

// Associated function di dalam impl:
ProjectSessionStore::create_session(&app_state.pool).await;

// Instance method dengan &self:
store.is_valid("session-id").await;
```

Keputusan terakhir: function PostgreSQL sebaiknya diletakkan langsung di level module. Dengan begitu controller memanggil:

```rust
let session_id = project_session_service::create_session(&app_state.pool)
    .await
    .expect("Failed to create MCP session");
```

`expect` hanya pendekatan sementara untuk memeriksa alur. Penanganan error yang lebih baik nantinya adalah mengubah error database menjadi HTTP response yang sesuai.

## 5. Error yang Ditemukan

### Error `create_session` tidak ditemukan

Pesan:

```text
error[E0425]: cannot find function `create_session` in module `project_session_service`
```

Penyebab: controller memanggil function pada level module, sedangkan function saat itu didefinisikan di dalam `impl ProjectSessionStore`.

Solusi yang disepakati: pindahkan function ke level module, bukan memanggilnya melalui struct.

### Warning import

Pernah muncul:

```text
warning: unused import: `self`
 --> src/services/oauth_authorize_code_service.rs:9:40
```

Warning tersebut bukan penyebab error `create_session`. Status perbaikannya belum diketahui.

## 6. Dugaan Masalah Reconnect

Pengguna mengamati bahwa setelah Disconnect lalu Connect kembali, sepertinya ChatGPT tidak mengirim `initialize`.

Hal ini **belum terbukti**. Beberapa kemungkinan:

1. Client memang tidak mengirim `initialize` ulang.
2. Client mengirim request lain tanpa session ID.
3. Konektor mempertahankan atau mengelola lifecycle koneksi pada lapisan lain.
4. Tidak ada request yang sampai ke server setelah tombol Connect ditekan.
5. Versi protokol atau transport yang digunakan client memiliki perilaku berbeda dari implementasi session yang diasumsikan.

Poin penting: server menyimpan session ID di PostgreSQL tidak otomatis membuat client mengirim kembali ID tersebut. Client harus mendukung dan menjalankan mekanisme itu.

## 7. Diagnosis yang Diusulkan

Tambahkan logging di handler `handle_mcp` pada `src/controllers/mcp_controller.rs` untuk mencatat:
- HTTP method.
- JSON-RPC `request.method`.
- Header masuk `mcp-session-id`.

Contoh log untuk JSON-RPC method:

```rust
println!("MCP REQUEST METHOD: {}", request.method);
```

Untuk membaca header, handler perlu menerima `HeaderMap` dari Axum:

```rust
use axum::http::HeaderMap;
```

Lalu:

```rust
println!(
    "MCP SESSION ID: {:?}",
    headers.get("mcp-session-id")
);
```

Setelah logging terpasang, lakukan pengujian:

1. Jalankan ulang `be-mcp`.
2. Connect MiniAgent/ChatGPT.
3. Catat apakah `initialize` diterima.
4. Disconnect.
5. Connect kembali.
6. Periksa log apakah ada `initialize`, `tools/list`, `tools/call`, atau tidak ada request.

Interpretasi:
- `initialize` muncul lagi: client memulai inisialisasi baru.
- Request lain muncul tanpa `initialize`: ada request yang sampai, tetapi tidak terlihat inisialisasi baru pada percobaan itu.
- Tidak ada request sama sekali: perlu memeriksa apakah konektor benar-benar menghubungi server.

## 8. Status dan Langkah Berikutnya

### Keputusan

- PostgreSQL menjadi penyimpanan utama session dan project aktif.
- `ProjectSessionStore` in-memory dapat dihapus setelah semua referensinya dimigrasikan.
- Function session diarahkan berada langsung di `project_session_service.rs`.
- Masa idle session yang dibahas: 30 menit.
- Sebelum mengubah lebih banyak kode session, lakukan observasi request saat reconnect.

### Pending / belum terkonfirmasi

- Apakah `project_session_service.rs` sudah sepenuhnya berisi function level-module.
- Apakah `app_state.rs` masih mengimpor atau menyimpan field `ProjectSessionStore`.
- Apakah `main.rs` masih membuat `ProjectSessionStore`.
- Apakah ada file lain yang masih mereferensikan struct tersebut.
- Apakah migration tabel `mcp_sessions` sudah dibuat dan berhasil dijalankan.
- Apakah `cargo check` sudah berhasil setelah perubahan.
- Apakah reconnect benar-benar tidak memanggil `initialize`.
- Apakah ChatGPT/MiniAgent mengirim header `Mcp-Session-Id` saat request lanjutan atau reconnect.

### Urutan kerja berikutnya

1. Lihat dan rapikan `project_session_service.rs`.
2. Periksa `app_state.rs`, `main.rs`, dan referensi lain terhadap `ProjectSessionStore`.
3. Pastikan migration tabel `mcp_sessions` sesuai dengan query.
4. Jalankan `cargo check` dan tangani error pertama.
5. Tambahkan logging request dan header pada `mcp_controller.rs`.
6. Uji Disconnect → Connect dan gunakan log sebagai bukti sebelum mengubah desain session.

**Titik mulai sesi berikutnya:** kirim isi `handle_mcp` terbaru dari `src/controllers/mcp_controller.rs` agar logging bisa dipasang sesuai struktur kode yang sekarang.
