# Rust Beginner Notes — MiniAgent

Catatan belajar Rust berdasarkan diskusi kita, menggunakan pendekatan Junior Practice dan perbandingan Java jika relevan.

## 1. Function (`fn`)

Membuat function untuk menjalankan instruksi.

```rust
fn say_hello() {
    println!("Hello Rust");
}

fn main() {
    say_hello();
}
```

Java: `void sayHello()`

## 2. Return (`->`)

Menentukan tipe nilai yang dikembalikan function.

```rust
fn get_age() -> i32 {
    33
}
```

Java: `int getAge()`

## 3. Some dan None

Digunakan ketika nilai mungkin tersedia atau tidak tersedia.

```rust
let name = Some("Fajri");

let empty: Option<&str> = None;
```

Java: `Optional<String>`

## 4. Result, Ok, dan Err

Menangani hasil operasi yang bisa berhasil atau gagal.

```rust
fn connect() -> Result<String, String> {
    Ok(String::from("Connected"))
}
```

Jika gagal:

```rust
Err(String::from("Connection failed"))
```

Java: konsepnya mirip penanganan keberhasilan dan exception, tetapi bukan mekanisme yang sama.

## 5. Match

Memeriksa beberapa kemungkinan nilai.

```rust
match connect() {
    Ok(message) => println!("{}", message),
    Err(error) => println!("{}", error),
}
```

Java: mirip `switch`, dengan kemampuan pattern matching.

## 6. Operator `?`

Meneruskan error secara otomatis jika operasi gagal.

```rust
fn check() -> Result<String, String> {
    let result = connect()?;

    Ok(result)
}
```

Jika `connect()` menghasilkan `Err`, function langsung mengembalikan error tersebut.

## 7. Closure

Function anonim yang bisa disimpan dalam variable.

```rust
let greeting = |name: &str| {
    println!("Hello {}", name);
};

greeting("Fajri");
```

Java:

```java
name -> System.out.println("Hello " + name);
```

## 8. for_each()

Menjalankan operasi untuk setiap item dalam kumpulan data.

```rust
let names = vec!["Fajri", "Budi", "Andi"];

names.iter().for_each(|name| {
    println!("{}", name);
});
```

Java: `names.forEach(name -> ...)`

## 9. move

Mengatur agar closure mengambil ownership variable yang digunakan.

```rust
let name = String::from("Fajri");

let task = move || {
    println!("{}", name);
};

task();
```

Karena `String` bukan `Copy`, ownership-nya berpindah ke closure.

## 10. clone()

Membuat salinan data.

```rust
let name = String::from("Fajri");

let new_name = name.clone();

println!("{}", name);
println!("{}", new_name);
```

Keduanya bisa digunakan karena memiliki data masing-masing.

## 11. self dan Self

`self` mengacu pada instance, sedangkan `Self` mengacu pada tipe struct.

```rust
struct User {
    name: String,
}

impl User {
    fn new(name: String) -> Self {
        Self { name }
    }

    fn get_name(&self) -> &str {
        &self.name
    }
}
```

Java: `self` paling dekat dengan `this`.

## 12. spawn_blocking()

Menjalankan pekerjaan blocking di thread khusus Tokio.

```rust
let result = tokio::task::spawn_blocking(move || {
    println!("Menjalankan SSH");
})
.await;
```

Digunakan dalam MiniAgent karena operasi SSH dari `ssh2` bersifat blocking.

## 13. await

Menunggu proses asynchronous selesai.

```rust
let result = some_async_function().await;
```

`.await` digunakan dalam konteks asynchronous untuk menunggu hasil Future.

## 14. Nested Result

Hasil bertingkat bisa muncul ketika `spawn_blocking()` menjalankan function yang juga mengembalikan `Result`.

```rust
let result = tokio::task::spawn_blocking(move || {
    connect(&ssh_config)
})
.await;

match result {
    Ok(Ok(session)) => {
        println!("SSH Connected");
    }
    Ok(Err(error)) => {
        println!("SSH Failed: {}", error);
    }
    Err(error) => {
        println!("Task Failed: {}", error);
    }
}
```

Artinya:

- `Ok(Ok(...))`: task berhasil dan koneksi berhasil.
- `Ok(Err(...))`: task berjalan, tetapi koneksi gagal.
- `Err(...)`: task Tokio gagal.

---

## Urutan Belajar Junior Practice

1. Function dan return.
2. `Option`, `Some`, dan `None`.
3. `Result`, `Ok`, dan `Err`.
4. `match` dan `?`.
5. Closure dan `for_each`.
6. Ownership, `move`, dan `clone`.
7. `self` dan `Self`.
8. `spawn_blocking` dan `.await`.

**Target:** Bisa membaca, memahami, dan menulis ulang contoh kode sendiri tanpa sekadar copy-paste.