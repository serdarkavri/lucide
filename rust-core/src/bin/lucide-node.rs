//! Faz 6.1: Bağımsız Lucide Topluluk Servis Düğümü (`lucide-node`).
//!
//! Herhangi bir Linux sunucu, Raspberry Pi, masaüstü veya Termux üzerinde çalıştırılabilir:
//!   `cargo run --release --bin lucide-node -- ./lucide-node-data`
//!
//! Başlatıldığında sabit `Service Node ID` çıktısını verir; Android istemcisi bu ID'yi
//! Ayarlar → Topluluk Servis Düğümleri listesine ekleyerek benzersiz `@kullanıcıadı`
//! tescili ve çevrimdışı şifreli posta kutusu (`/lucide/mailbox/1`) kullanabilir.

use std::path::PathBuf;

use lucide_core::service_node::{load_or_create_node_key, LucideServiceNode};

#[tokio::main]
async fn main() {
    let data_dir = std::env::args()
        .nth(1)
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("./lucide-node-data"));

    let secret_key = match load_or_create_node_key(&data_dir) {
        Ok(key) => key,
        Err(err) => {
            eprintln!("lucide-node anahtar hatası: {err}");
            std::process::exit(1);
        }
    };

    let node = match LucideServiceNode::bind(Some(data_dir.clone()), secret_key).await {
        Ok(n) => n,
        Err(err) => {
            eprintln!("lucide-node başlatılamadı: {err}");
            std::process::exit(1);
        }
    };

    println!("============================================================");
    println!("  Lucide Community Service Node aktif!");
    println!("  Node ID : {}", node.node_id());
    println!("  Veri    : {}", data_dir.display());
    println!("  Protokol: /lucide/names/1 + /lucide/mailbox/1");
    println!("  Çıkmak için Ctrl+C basın.");
    println!("============================================================");

    std::future::pending::<()>().await;
    node.shutdown().await;
}
