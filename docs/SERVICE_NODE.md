# Lucide Topluluk Servis Düğümü (`lucide-node`) Kurulum Rehberi

`lucide-node`, merkezi otorite ve telefon numarası olmadan:
- **Benzersiz `@kullanıcıadı` tescili** (`/lucide/names/1`, BLAKE3 PoW + Ed25519 imzalı),
- **Sıfır-bilgi çevrimdışı posta kutusu** (`/lucide/mailbox/1`, 14 gün TTL şifreli zarf),
- **Düğümler arası Gossip + Anti-Entropy çoğaltması** (`/lucide/sync/1` + `/lucide/node-mesh/1`)

sunan saf Rust, tek dosya (sıfır veritabanı / sıfır Docker / sıfır OpenSSL) servis düğümüdür.

## 1. Hızlı Kurulum (Linux VPS / Oracle Cloud Always Free / Raspberry Pi)

Rust kurmadan doğrudan GitHub Releases üzerindeki hazır ikiliyi indirin:

### x86_64 VPS (Ubuntu / Debian / Hetzner / DigitalOcean)
```bash
sudo curl -L -o /usr/local/bin/lucide-node   https://github.com/serdarkavri/lucide/releases/latest/download/lucide-node-linux-x86_64
sudo chmod +x /usr/local/bin/lucide-node
```

### ARM64 VPS (Oracle Cloud Always Free / Raspberry Pi 4–5)
```bash
sudo curl -L -o /usr/local/bin/lucide-node   https://github.com/serdarkavri/lucide/releases/latest/download/lucide-node-linux-aarch64
sudo chmod +x /usr/local/bin/lucide-node
```

> Port yönlendirme veya alan adı/SSL gerekmez: `iroh` QUIC + NAT geçişi ve şifreli relay kullanır.

## 2. 7/24 `systemd` Servisi Olarak Çalıştırma

`/etc/systemd/system/lucide-node.service` dosyasını oluşturun:

```ini
[Unit]
Description=Lucide Decentralized Community Service Node
After=network-online.target
Wants=network-online.target

[Service]
Type=simple
ExecStart=/usr/local/bin/lucide-node --data-dir /var/lib/lucide-node
Restart=always
RestartSec=5
User=nobody
StateDirectory=lucide-node

[Install]
WantedBy=multi-user.target
```

Etkinleştirin ve **Node ID** çıktısını görün:
```bash
sudo systemctl daemon-reload
sudo systemctl enable --now lucide-node
journalctl -u lucide-node -n 20 --no-pager
```

## 3. Birden Fazla Düğümü Mesh Ağına Bağlama (`--peers`)

İki veya daha fazla düğümü birbirine bağladığınızda, herhangi bir düğümde tescil edilen `@kullanıcıadı` kayıtları saniyeler içinde diğer düğümlere çoğaltılır ve **bir düğüm kapansa bile kayıtlar kaybolmaz**:

```bash
# Düğüm B üzerinde, Düğüm A'nın 64-hex Node ID'sini eş olarak verin:
/usr/local/bin/lucide-node   --data-dir /var/lib/lucide-node   --peers <NODE_A_64_HEX_ID>
```

Birden fazla eş virgülle ayrılabilir (`--peers ID1,ID2` veya `LUCIDE_PEERS=ID1,ID2`). Tamamen izole özel bir topluluk ağı kurmak için `--private` bayrağını kullanın.
