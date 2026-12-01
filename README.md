# Kordite

A lightweight, native Discord client built with Rust. No Electron. Designed for older and low-end hardware.

> **Unofficial.** Not endorsed by Discord. Using user accounts with third-party clients may violate Discord's Terms of Service.

---

![Kordite UI](pic/w.png)

---

## Downloads

Pre-built binaries are on the [Releases](https://github.com/nw4m/kordite/releases/latest) page.

| Platform | File |
|----------|------|
| Linux x64 | `kordite,linux,x64` |
| Linux x86 | `kordite,linux,x86` |
| Windows x64 | `kordite,windows,x64.exe` |
| Windows x86 | `kordite,windows,x86.exe` |

### Linux

```sh
chmod +x "kordite,linux,x64"
"./kordite,linux,x64"
```

Requires `libwebkit2gtk-4.1`:

```sh
# Arch / CachyOS / Manjaro
sudo pacman -S webkit2gtk-4.1

# Ubuntu / Debian
sudo apt install libwebkit2gtk-4.1-0
```

### Windows

Download and run the `.exe` directly. No installer needed.

---

## Features

- **QR code login** — scan with Discord mobile, no password needed
- **Token login** as a fallback
- Session saved in OS keychain — stay logged in
- Real-time messages via Discord gateway
- Send, reply, edit, delete messages
- File and image upload (up to 25MB)
- Bot embeds, Components v1 and v2, stickers
- Add and remove reactions, emoji picker with server emojis
- @ mention and # channel autocomplete
- Right-click context menu on messages
- Channels you can't access show a lock instead of an error
- Arabic and RTL text support

---

## Building

Requires Rust stable and `libwebkit2gtk-4.1-dev` on Linux.

```sh
git clone https://github.com/nw4m/kordite
cd kordite
cargo build --release -p kordite
./target/release/kordite
```

---

## License

[MIT](LICENSE)
