# Kordite

lightweight discord client built for old hardware. runs on windows 7, 2gb ram, 32bit.

no electron. no chromium. just rust.

## building

```bash
cargo build --release
```

for windows 32bit specifically:
```bash
rustup target add i686-pc-windows-msvc
cargo build --release --target i686-pc-windows-msvc
```

## plugins

drop `.js` files in a `plugins/` folder next to the binary.  
see `plugins/example.js` for the API.

vencord plugins that only use message hooks will work with minor adjustments.  
browser DOM plugins won't work, this isn't a browser.

## what works

- [x] login with token
- [x] view servers and channels  
- [x] read messages
- [x] send messages
- [x] real-time events via gateway
- [x] plugin system (message hooks)
- [x] image attachments (png, jpg, gif, webp)
- [ ] voice (not possible without discord's private protocol)
- [ ] plugin manager UI (coming later)

## login

use your discord token directly. to get it:  
open discord web → F12 → Network tab → any request → Authorization header.

## platforms

| platform | status |
|---|---|
| windows 7+ 32bit | ✅ |
| windows 10/11 64bit | ✅ |
| linux x86/x64 | ✅ |
| macos | ✅ |
