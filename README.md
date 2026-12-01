# Kordite

A lightweight, native Discord client built with Rust + WebView. Designed for older hardware with low RAM and no Electron overhead.

> ⚠️ Unofficial. Not endorsed by Discord. Using user accounts with third-party clients may violate Discord's ToS.

---

## Features

### Core
- 🔐 **Email + Password login** with MFA/2FA support
- 🔑 **Token login** as an alternative
- 💾 **Session persistence** — stays logged in across restarts (OS keychain)
- 🌐 **Gateway connection** — real-time messages via Discord WebSocket
- 📡 **Servers & Channels** — full guild list with categories

### Messaging
- 💬 **Send & receive messages** in real-time
- ↩️ **Reply** to messages (with reference shown)
- ✏️ **Edit** your own messages
- 🗑️ **Delete** your own messages
- 📎 **File & media upload** — images, videos, documents (up to 25MB)
- 🔒 **No permission** channels show a lock icon instead of crashing

### Rich Content
- 🖼️ **Inline images** — attachments displayed directly in chat
- 📦 **Bot embeds** — full embed rendering (title, description, fields, images, footer, color bar)
- 🔘 **Components v1 & v2** — buttons, selects, text display, media gallery, containers, separators
- 🎭 **Stickers** — displayed inline
- 💬 **Replies** — referenced message shown above

### Reactions & Emoji
- 😀 **Add/remove reactions** — click existing reactions to toggle
- ⚡ **Quick reaction bar** — hover over a message for fast emoji access
- 🎨 **Emoji picker** — standard emoji + server custom emoji
- 🔡 **Emoji autocomplete** — type `:` to search by name
- 🖥️ **Server emoji** support — animated and static

### Autocomplete
- **@mentions** — type `@` to search and select server members
- **#channels** — type `#` to link channels
- **:emoji:** — type `:name` to find emoji

### Direct Messages
- 📩 **DM list** with avatars
- 👥 **Group DMs** supported

### UI
- 🎨 **Discord-inspired dark theme** (Serein Standard Dark palette)
- 🖱️ **Right-click context menu** — Reply / Add Reaction / Edit / Delete
- 🔼 **Hover action bar** — quick access to react, reply, edit
- 🌍 **Arabic/RTL text** rendering
- 🏷️ **Grouped messages** — consecutive messages from same author are grouped
- 📐 **Resizable window** — min 680×440

---

## Downloads

Pre-built binaries are on the [Releases](https://github.com/nw4m/kordite/releases) page.

| Platform | File |
|----------|------|
| Linux x64 | `kordite,linux,x64` |
| Windows x64 | `kordite,windows,x64.exe` *(when available)* |

### Linux

```sh
chmod +x kordite,linux,x64
./kordite,linux,x64
```

**Requirements:** `libwebkit2gtk-4.1` (usually pre-installed on modern distros)

```sh
# Ubuntu/Debian
sudo apt install libwebkit2gtk-4.1-0

# Arch/CachyOS
sudo pacman -S webkit2gtk-4.1
```

### Windows

Download and run the `.exe` directly. No installer needed.

---

## Building from source

**Requirements:** Rust stable, `libwebkit2gtk-4.1-dev` (Linux)

```sh
git clone https://github.com/nw4m/kordite
cd kordite
cargo build --release -p kordite
./target/release/kordite
```

---

## Architecture

- **Backend**: Rust — API calls, WebSocket gateway, session storage, file uploads
- **Frontend**: HTML/CSS/JS — served via embedded WebView (wry + tao)
- **IPC**: Custom `window.ipc.postMessage` bridge between JS and Rust
- **No Electron** — uses the system's native WebKit2GTK on Linux, WebView2 on Windows

---

## Plugin support

Place `.js` plugin files in `~/.config/kordite/plugins/`. Plugins use a Vencord-compatible metadata format.

---

## License

MIT
