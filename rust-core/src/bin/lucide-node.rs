//! Faz 6.1–6.3: Bağımsız Lucide Topluluk Servis Düğümü (`lucide-node`).
//!
//! Linux VPS (Oracle Always Free, Hetzner, DigitalOcean), Raspberry Pi, masaüstü
//! veya Termux üzerinde çalışır:
//!   `lucide-node --data-dir ~/.local/share/lucide-node --peers <NODE_ID_1>,<NODE_ID_2>`
//!
//! - Varsayılan mod (Topluluk Mesh): `/lucide/names/1` + `/lucide/mailbox/1` +
//!   `/lucide/sync/1` + `iroh-gossip` düğümler arası `@kullanıcıadı` çoğaltması.
//! - Özel mod (`--private`): Dış düğümlerle eşleşmeden yalnızca yerel/özel ağa hizmet verir.

use std::path::PathBuf;
use std::str::FromStr;

use iroh::PublicKey;
use lucide_core::service_node::{load_or_create_node_key, LucideServiceNode};

fn parse_peer_list(raw: &str, out: &mut Vec<PublicKey>) {
    for part in raw.split(',').map(str::trim).filter(|s| !s.is_empty()) {
        match PublicKey::from_str(part) {
            Ok(pk) => {
                if !out.contains(&pk) {
                    out.push(pk);
                }
            }
            Err(err) => {
                eprintln!("Uyarı: geçersiz eş Node ID atlandı ({part}): {err}");
            }
        }
    }
}

fn print_usage() {
    println!("Kullanım: lucide-node [SEÇENEKLER] [VERİ_DİZİNİ]");
    println!("  --data-dir <DİZİN>        Anahtar ve veri dizini (varsayılan: ./lucide-node-data)");
    println!("  --peer <NODE_ID>          Eş servis düğümü ID'si (birden fazla kez verilebilir)");
    println!("  --peers <ID1,ID2,...>     Virgülle ayrılmış eş servis düğümleri (veya LUCIDE_PEERS env)");
    println!("  --private                 İzole özel mod (düğümler arası gossip/sync kapalı)");
    println!("  -h, --help                Bu yardımı göster");
}

#[tokio::main]
async fn main() {
    let mut data_dir: Option<PathBuf> = None;
    let mut peers: Vec<PublicKey> = Vec::new();
    let mut private_mode = false;

    if let Ok(env_peers) = std::env::var("LUCIDE_PEERS") {
        parse_peer_list(&env_peers, &mut peers);
    }

    let mut args = std::env::args().skip(1);
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "-h" | "--help" => {
                print_usage();
                return;
            }
            "--private" => {
                private_mode = true;
            }
            "--data-dir" => {
                let Some(val) = args.next() else {
                    eprintln!("Hata: --data-dir için dizin yolu gerekli.");
                    std::process::exit(2);
                };
                data_dir = Some(PathBuf::from(val));
            }
            "--peer" | "--peers" => {
                let Some(val) = args.next() else {
                    eprintln!("Hata: {arg} için en az bir 64-hex Node ID gerekli.");
                    std::process::exit(2);
                };
                parse_peer_list(&val, &mut peers);
            }
            other if other.starts_with("--") => {
                eprintln!("Bilinmeyen seçenek: {other}");
                print_usage();
                std::process::exit(2);
            }
            positional => {
                if data_dir.is_none() {
                    data_dir = Some(PathBuf::from(positional));
                }
            }
        }
    }

    let data_dir = data_dir.unwrap_or_else(|| PathBuf::from("./lucide-node-data"));
    let secret_key = match load_or_create_node_key(&data_dir) {
        Ok(key) => key,
        Err(err) => {
            eprintln!("lucide-node anahtar hatası: {err}");
            std::process::exit(1);
        }
    };

    let peer_count = peers.len();
    let node = match LucideServiceNode::bind_with_peers(
        Some(data_dir.clone()),
        secret_key,
        peers,
        private_mode,
    )
    .await
    {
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
    if private_mode {
        println!("  Mod     : Özel / İzole (--private)");
        println!("  Protokol: /lucide/names/1 + /lucide/mailbox/1");
    } else {
        println!("  Mod     : Topluluk Mesh (eş düğüm: {peer_count})");
        println!("  Protokol: /lucide/names/1 + /lucide/mailbox/1 + /lucide/sync/1 + gossip");
    }
    println!("  Çıkmak için Ctrl+C basın.");
    println!("============================================================");

    std::future::pending::<()>().await;
    node.shutdown().await;
}
